//! Generate statements from validated identifiers only. All application data
//! stays in bound parameters, including the JSON input used to populate columns.
use super::*;
use std::collections::BTreeMap;

#[derive(Debug)]
pub(super) struct Statements {
    pub table: Option<super::query::Table>,
    pub insert: String,
    pub replace: String,
    pub delete: String,
    pub fetch: String,
    pub page: String,
}
impl Default for Statements {
    fn default() -> Self {
        Self {
            table: None,
            insert: "INSERT INTO swift_records(payload) VALUES(?1)".into(),
            replace: "UPDATE swift_records SET payload=?1 WHERE id=?2".into(),
            delete: "DELETE FROM swift_records WHERE id=?1".into(),
            fetch: "SELECT payload FROM swift_records WHERE id=?1".into(),
            page: "SELECT id,payload FROM swift_records WHERE id>?1 ORDER BY id LIMIT ?2".into(),
        }
    }
}
fn identifier(key: &str) -> Result<&str, String> {
    if key.len() > 63
        || !key.starts_with(|c: char| c.is_ascii_alphabetic())
        || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(format!("invalid table or field name '{key}'"));
    }
    Ok(key)
}

pub(super) fn open(path: &str, f: &[(String, Arc<Value>)]) -> Result<Store, String> {
    let name = identifier(as_text(&f[0].1)?)?.to_ascii_lowercase();
    let table = format!("zpp_{name}");
    let schema = model::schema(&f[1].1)?;
    let fields = schema["properties"]
        .as_object()
        .filter(|p| !p.is_empty() && p.len() <= 50)
        .ok_or("Table needs a record with 1 to 50 scalar fields")?;
    let Data::List(items) = &f[2].1.data else {
        return Err("expected a list of references".into());
    };
    let mut refs = BTreeMap::new();
    for item in items {
        let Data::Record(kind, v) = &item.data else {
            return Err("expected Reference".into());
        };
        if kind != "!swift:Reference" {
            return Err("expected Reference".into());
        }
        let key = identifier(as_text(&v[0].1)?)?;
        let target = identifier(as_text(&v[1].1)?)?.to_ascii_lowercase();
        if !fields.contains_key(key) || refs.insert(key, target).is_some() {
            return Err(format!("unknown or repeated reference '{key}'"));
        }
    }
    let mut seen = HashSet::from(["id".to_owned()]);
    let mut definitions = vec![];
    let mut columns = vec![];
    let mut extracts = vec![];
    let mut updates = vec![];
    let mut pairs = vec![];
    for (key, s) in fields {
        identifier(key)?;
        if !seen.insert(key.to_ascii_lowercase()) {
            return Err(format!("duplicate or reserved field '{key}'"));
        }
        let col = format!("\"{key}\"");
        let nullable = s["anyOf"].is_array();
        let kind = if nullable {
            &s["anyOf"][0]["type"]
        } else {
            &s["type"]
        };
        let ty = match kind.as_str() {
            Some("boolean" | "integer") => "INTEGER",
            Some("number") => "REAL",
            Some("string") => "TEXT",
            _ => return Err(format!("unsupported column '{key}'. Use a scalar field")),
        };
        let mut definition = format!("{col} {ty}");
        if !nullable {
            definition.push_str(" NOT NULL")
        }
        if let Some(parent) = refs.get(key.as_str()) {
            if kind != "integer" {
                return Err(format!("reference '{key}' must be an integer"));
            }
            definition.push_str(&format!(" REFERENCES zpp_{parent}(id) ON DELETE RESTRICT"));
        }
        let expr = if kind == "boolean" {
            definition.push_str(&format!(" CHECK({col} IN (0,1))"));
            format!("json(CASE {col} WHEN 1 THEN 'true' WHEN 0 THEN 'false' ELSE 'null' END)")
        } else {
            col.clone()
        };
        let extract = format!("json_extract(?1,'$.{key}')");
        pairs.push(format!("'{key}',{expr}"));
        updates.push(format!("{col}={extract}"));
        definitions.push(definition);
        columns.push(col);
        extracts.push(extract);
    }
    let metadata = serde_json::json!({"model":schema,"references":refs}).to_string();
    let err = |e: rusqlite::Error| e.to_string();
    let mut db = connect(path)?;
    db.db
        .pragma_update(None, "foreign_keys", true)
        .map_err(err)?;
    let tx = db
        .db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS swift_tables(name TEXT PRIMARY KEY,model TEXT NOT NULL)",
    )
    .map_err(err)?;
    let prior: Option<String> = tx
        .query_row(
            "SELECT model FROM swift_tables WHERE name=?1",
            [&name],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    let definition = format!(
        "CREATE TABLE {table}(id INTEGER PRIMARY KEY AUTOINCREMENT, {}) STRICT",
        definitions.join(",")
    );
    if let Some(previous) = prior {
        if previous != metadata {
            return Err(format!("schema mismatch for table '{name}'"));
        }
    } else {
        for parent in refs.values() {
            if parent != &name
                && !tx
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM swift_tables WHERE name=?1)",
                        [parent],
                        |r| r.get::<_, bool>(0),
                    )
                    .map_err(err)?
            {
                return Err(format!("open referenced table '{parent}' first"));
            }
        }
        tx.execute_batch(&definition).map_err(err)?;
        tx.execute(
            "INSERT INTO swift_tables VALUES(?1,?2)",
            params![name, metadata],
        )
        .map_err(err)?;
    }
    // The existing metadata describes the intended schema. Compare the
    // actual SQLite definition too, including constraints and references.
    let actual: Option<String> = tx
        .query_row(
            "SELECT sql FROM sqlite_schema WHERE type='table' AND name=?1",
            [&table],
            |row| row.get(0),
        )
        .optional()
        .map_err(err)?;
    let extra: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE tbl_name=?1 AND type IN ('index','trigger'))",
        [&table], |row| row.get(0),
    ).map_err(err)?;
    if actual.as_deref() != Some(&definition) || extra {
        return Err(format!("schema drift for table '{name}'"));
    }
    for parent in refs.values() {
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name=?1)",
                [format!("zpp_{parent}")],
                |row| row.get(0),
            )
            .map_err(err)?;
        if !exists {
            return Err(format!("schema drift for referenced table '{parent}'"));
        }
    }
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS swift_table_history(
        name TEXT NOT NULL, version INTEGER NOT NULL, model TEXT NOT NULL, definition TEXT NOT NULL,
        PRIMARY KEY(name, version))",
    )
    .map_err(err)?;
    let history: Option<(i64,String,String)> = tx.query_row(
        "SELECT version,model,definition FROM swift_table_history WHERE name=?1 ORDER BY version DESC LIMIT 1",
        [&name], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?)),
    ).optional().map_err(err)?;
    match history {
        None => {
            tx.execute(
                "INSERT INTO swift_table_history VALUES(?1,1,?2,?3)",
                params![name, metadata, definition],
            )
            .map_err(err)?;
        }
        Some((1, prior, sql)) if prior == metadata && sql == definition => {}
        _ => return Err(format!("schema drift in history for table '{name}'")),
    }
    tx.commit().map_err(err)?;
    let object = format!("json_object({})", pairs.join(","));
    let sql = Statements {
        table: Some(super::query::Table {
            name: table.clone(),
            schema,
            references: refs
                .into_iter()
                .map(|(field, target)| (field.to_owned(), target))
                .collect(),
        }),
        insert: format!(
            "INSERT INTO {table}({}) VALUES({})",
            columns.join(","),
            extracts.join(",")
        ),
        replace: format!("UPDATE {table} SET {} WHERE id=?2", updates.join(",")),
        delete: format!("DELETE FROM {table} WHERE id=?1"),
        fetch: format!("SELECT {object} FROM {table} WHERE id=?1"),
        page: format!("SELECT id,{object} FROM {table} WHERE id>?1 ORDER BY id LIMIT ?2"),
    };
    Ok(Store {
        backend: Backend::Sqlite(Box::new((parking_lot::Mutex::new(db), sql))),
        prototype: f[1].1.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fields() -> Vec<(String, Arc<Value>)> {
        vec![
            ("name".into(), string("Tasks")),
            (
                "model".into(),
                make(
                    Data::Record("Task".into(), vec![("title".into(), string(""))]),
                    0,
                ),
            ),
            ("references".into(), make(Data::List(vec![]), 0)),
        ]
    }
    #[test]
    fn concurrent_initialization_records_one_baseline() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("shared.db");
        let path = db.to_str().unwrap();
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| drop(open(path, &fields()).unwrap()));
            }
        });
        let db = Connection::open(path).unwrap();
        let count: i64 = db
            .query_row(
                "SELECT count(*) FROM swift_table_history WHERE name='tasks' AND version=1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn rejects_physical_drift_with_intact_metadata() {
        let tmp = tempfile::tempdir().unwrap();
        for (index, sql) in [
            "ALTER TABLE zpp_tasks ADD COLUMN unexpected TEXT",
            "CREATE UNIQUE INDEX extra ON zpp_tasks(title)",
            "DROP TABLE zpp_tasks",
        ]
        .iter()
        .enumerate()
        {
            let db = tmp.path().join(format!("{index}.db"));
            let path = db.to_str().unwrap();
            drop(open(path, &fields()).unwrap());
            Connection::open(path).unwrap().execute_batch(sql).unwrap();
            assert!(open(path, &fields()).unwrap_err().contains("schema drift"));
        }
    }
}
