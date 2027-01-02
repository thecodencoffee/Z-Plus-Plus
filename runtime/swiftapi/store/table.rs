//! Generate statements from validated identifiers only. All application data
//! stays in bound parameters, including the JSON input used to populate columns.
use super::*;
use std::collections::BTreeMap;

#[derive(Debug)]
pub(super) struct Statements {
    pub table: Option<super::query::Table>,
    pub versioned: bool,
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
            versioned: false,
            insert: "INSERT INTO swift_records(payload) VALUES(?1)".into(),
            replace: "UPDATE swift_records SET payload=?1 WHERE id=?2".into(),
            delete: "DELETE FROM swift_records WHERE id=?1".into(),
            fetch: "SELECT payload FROM swift_records WHERE id=?1".into(),
            page: "SELECT id,payload FROM swift_records WHERE id>?1 ORDER BY id LIMIT ?2".into(),
        }
    }
}
pub(super) fn identifier(key: &str) -> Result<&str, String> {
    if key.len() > 63
        || !key.starts_with(|c: char| c.is_ascii_alphabetic())
        || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(format!("invalid table or field name '{key}'"));
    }
    Ok(key)
}

pub(super) fn layout(f: &[(String, Arc<Value>)]) -> Result<Layout, String> {
    let name = identifier(as_text(&f[0].1)?)?.to_ascii_lowercase();
    let table = format!("hydro_{name}");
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
            definition.push_str(&format!(
                " REFERENCES hydro_{parent}(id) ON DELETE RESTRICT"
            ));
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
    let definition = format!(
        "CREATE TABLE {table}(id INTEGER PRIMARY KEY AUTOINCREMENT, {}) STRICT",
        definitions.join(",")
    );
    let object = format!("json_object({})", pairs.join(","));
    let sql = Statements {
        versioned: false,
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
    Ok(Layout {
        name,
        table,
        metadata,
        definition,
        definitions,
        sql,
        prototype: f[1].1.clone(),
    })
}

pub(super) struct Layout {
    name: String,
    table: String,
    metadata: String,
    definition: String,
    definitions: Vec<String>,
    pub sql: Statements,
    pub prototype: Arc<Value>,
}

impl Layout {
    fn check(&self, tx: &rusqlite::Transaction<'_>) -> Result<(), String> {
        let err = |e: rusqlite::Error| e.to_string();
        let table = &self.table;
        let name = &self.name;
        let definition = &self.definition;
        let refs = &self.sql.table.as_ref().unwrap().references;
        // The existing metadata describes the intended schema. Compare the
        // actual SQLite definition too, including constraints and references.
        let actual: Option<String> = tx
            .query_row(
                "SELECT sql FROM sqlite_schema WHERE type='table' AND name=?1",
                [table],
                |row| row.get(0),
            )
            .optional()
            .map_err(err)?;
        let extra: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE tbl_name=?1 AND type IN ('index','trigger'))",
        [table], |row| row.get(0),
    ).map_err(err)?;
        // SQLite inserts a comma and space when appending a column.
        if actual.as_deref().map(|sql| {
            // SQLite quotes the physical identifier after ALTER TABLE RENAME.
            let mut normalized = sql.replace(&format!("\"{table}\""), table);
            for parent in refs.values() {
                let target = format!("hydro_{parent}");
                normalized = normalized.replace(&format!("\"{target}\""), &target);
            }
            normalized.replace(", ", ",")
        }) != Some(definition.replace(", ", ","))
            || extra
        {
            return Err(format!("schema drift for table '{name}'"));
        }
        for parent in refs.values() {
            let exists: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name=?1)",
                    [format!("hydro_{parent}")],
                    |row| row.get(0),
                )
                .map_err(err)?;
            if !exists {
                return Err(format!("schema drift for referenced table '{parent}'"));
            }
        }
        Ok(())
    }

    fn history(&self, tx: &rusqlite::Transaction<'_>, version: i64) -> Result<(), String> {
        tx.execute(
            "INSERT INTO swift_table_history VALUES(?1,?2,?3,?4)",
            params![self.name, version, self.metadata, self.definition],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }
}

pub(super) fn open(path: &str, f: &[(String, Arc<Value>)]) -> Result<Store, String> {
    initialize(path, layout(f)?, None)
}

pub(super) fn migrate(
    path: &str,
    version: i64,
    previous: &Value,
    next: &Value,
    upgrade: Callback,
) -> Result<Store, String> {
    let (new, old) = migration_layouts(previous, next)?;
    initialize(path, new, Some((version, old, upgrade)))
}

pub(super) fn migration_layouts(
    previous: &Value,
    next: &Value,
) -> Result<(Layout, Layout), String> {
    let table = |v: &Value| match &v.data {
        Data::Record(n, f) if n == "!swift:Table" => layout(f),
        _ => Err("table migration requires two Table records".into()),
    };
    let old = table(previous)?;
    let new = table(next)?;
    if old.name != new.name
        || !new.definitions.starts_with(&old.definitions)
        || new.definitions.len() <= old.definitions.len()
        || new.definitions[old.definitions.len()..]
            .iter()
            .any(|s| s.contains(" NOT NULL"))
    {
        return Err("table migrations may only append nullable columns".into());
    }
    let old_schema = &old.sql.table.as_ref().unwrap().schema;
    let new_schema = &new.sql.table.as_ref().unwrap().schema;
    if old_schema["properties"]
        .as_object()
        .unwrap()
        .iter()
        .any(|(key, v)| new_schema["properties"][key] != *v)
    {
        return Err("existing column models must remain unchanged".into());
    }
    Ok((new, old))
}

pub(super) fn upgrade_row(
    old: &Value,
    target: &Value,
    upgrade: Callback,
    before: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    let original = model::decode(old, before, vec![]).map_err(|_| "invalid previous table row")?;
    let updated = model::encode(&upgrade.call(&original)).ok_or("invalid upgrade result")?;
    let valid = model::decode(target, &updated, vec![]).map_err(|_| "invalid migrated row")?;
    let after = model::encode(&valid).ok_or("invalid migrated row")?;
    if before
        .as_object()
        .ok_or("invalid previous table row")?
        .iter()
        .any(|(k, v)| after[k] != *v)
    {
        return Err("migration changed an existing field".into());
    }
    Ok(after)
}

fn initialize(
    path: &str,
    target: Layout,
    migration: Option<(i64, Layout, Callback)>,
) -> Result<Store, String> {
    let name = &target.name;
    let table = &target.table;
    let metadata = &target.metadata;
    let definition = &target.definition;
    let refs = &target.sql.table.as_ref().unwrap().references;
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
            [name],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS swift_table_history(
        name TEXT NOT NULL, version INTEGER NOT NULL, model TEXT NOT NULL, definition TEXT NOT NULL,
        PRIMARY KEY(name, version))",
    )
    .map_err(err)?;
    let history: Option<(i64,String,String)> = tx.query_row(
        "SELECT version,model,definition FROM swift_table_history WHERE name=?1 ORDER BY version DESC LIMIT 1",
        [name], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?)),
    ).optional().map_err(err)?;
    if let Some(ref previous) = prior {
        let legacy = history.is_none();
        let (version, saved, ddl) = history.unwrap_or_else(|| (1, previous.clone(), String::new()));
        if *previous != saved {
            return Err(format!("schema drift in history for table '{name}'"));
        }
        if previous == metadata {
            target.check(&tx)?;
            if legacy {
                target.history(&tx, 1)?;
            } else if ddl != *definition {
                return Err(format!("schema drift in history for table '{name}'"));
            }
            if let Some((next, old, _)) = migration {
                if next != version {
                    return Err("wrong table migration version".into());
                }
                let matches_prior:bool=tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM swift_table_history WHERE name=?1 AND version=?2 AND model=?3 AND definition=?4)",
                    params![name,next-1,old.metadata,old.definition],|r|r.get(0)
                ).map_err(err)?;
                if !matches_prior {
                    return Err("table migration history mismatch".into());
                }
            }
        } else {
            let Some((next, old, upgrade)) = migration else {
                return Err(format!("schema mismatch for table '{name}'"));
            };
            if version != next - 1
                || old.metadata != *previous
                || (!legacy && ddl != old.definition)
            {
                return Err(
                    "table migration requires the preceding version and matching schema".into(),
                );
            }
            old.check(&tx)?;
            if legacy {
                old.history(&tx, 1)?;
            }
            for col in &target.definitions[old.definitions.len()..] {
                tx.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {col}"))
                    .map_err(err)?;
            }
            target.check(&tx)?;
            let mut cursor = 0i64;
            loop {
                let row: Option<(i64, String)> = tx
                    .query_row(&old.sql.page, params![cursor, 1], |r| {
                        Ok((r.get(0)?, r.get(1)?))
                    })
                    .optional()
                    .map_err(err)?;
                let Some((id, raw)) = row else { break };
                let before: serde_json::Value =
                    serde_json::from_str(&raw).map_err(|_| "invalid stored row")?;
                let after = upgrade_row(&old.prototype, &target.prototype, upgrade, &before)?;
                tx.execute(&target.sql.replace, params![after.to_string(), id])
                    .map_err(err)?;
                cursor = id;
            }
            tx.execute(
                "UPDATE swift_tables SET model=?1 WHERE name=?2",
                params![metadata, name],
            )
            .map_err(err)?;
            target.history(&tx, next)?;
        }
    } else {
        if migration.is_some() || history.is_some() {
            return Err("missing previous table schema".into());
        }
        for parent in refs.values() {
            if parent != name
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
        tx.execute_batch(definition).map_err(err)?;
        tx.execute(
            "INSERT INTO swift_tables VALUES(?1,?2)",
            params![name, metadata],
        )
        .map_err(err)?;
        target.check(&tx)?;
        target.history(&tx, 1)?;
    }
    tx.commit().map_err(err)?;
    Ok(Store {
        backend: Backend::Sqlite(Box::new((
            pool::SqlitePool::new(path, db, true),
            target.sql,
        ))),
        prototype: target.prototype,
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
            "ALTER TABLE hydro_tasks ADD COLUMN unexpected TEXT",
            "CREATE UNIQUE INDEX extra ON hydro_tasks(title)",
            "DROP TABLE hydro_tasks",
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
