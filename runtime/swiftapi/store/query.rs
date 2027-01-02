//! Compile only declared table columns and relationship edges.
//! All operand data, including pagination, is bound separately.
use super::*;
use rusqlite::{params_from_iter, types::Value as Sql};
use serde_json::Value as Json;

type Result<T> = std::result::Result<T, u16>;
const INVALID: u16 = 422;
const STORAGE: u16 = 500;

#[derive(Debug, Clone)]
pub(super) struct Table {
    pub name: String,
    pub schema: Json,
    pub references: HashMap<String, String>,
}

fn fields<'a>(v: &'a Value, expected: &str) -> Result<&'a [(String, Arc<Value>)]> {
    match &v.data {
        Data::Record(name, values) if name == expected => Ok(values),
        _ => Err(INVALID),
    }
}
fn text(v: &Value) -> Result<&str> {
    as_text(v).map_err(|_| INVALID)
}
fn list(v: &Value) -> Result<&[Arc<Value>]> {
    match &v.data {
        Data::List(items) if items.len() <= 64 => Ok(items),
        _ => Err(INVALID),
    }
}
fn integer(v: &Value) -> Result<i64> {
    match &v.data {
        Data::Number(n) if n.is_integer() => n.to_integer().to_i64().ok_or(INVALID),
        _ => Err(INVALID),
    }
}

struct Column {
    expression: String,
    kind: String,
    nullable: bool,
}
fn columns(
    schema: &Json,
    alias: &str,
    prefix: &str,
    nullable: bool,
    out: &mut HashMap<String, Column>,
) -> Result<()> {
    let props = schema["properties"].as_object().ok_or(STORAGE)?;
    for (name, model) in props {
        // Stored metadata is untrusted until its identifiers are checked.
        if !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') || name.is_empty() {
            return Err(STORAGE);
        }
        let optional = model["anyOf"].is_array();
        let rule = if optional { &model["anyOf"][0] } else { model };
        let kind = rule["type"].as_str().ok_or(STORAGE)?;
        if !matches!(kind, "integer" | "boolean" | "number" | "string") {
            return Err(STORAGE);
        }
        let key = format!("{prefix}{name}");
        let column = Column {
            expression: format!("{alias}.\"{name}\""),
            kind: kind.to_owned(),
            nullable: optional || nullable,
        };
        if out.insert(key, column).is_some() {
            return Err(INVALID);
        }
    }
    if out
        .insert(
            format!("{prefix}id"),
            Column {
                expression: format!("{alias}.id"),
                kind: "integer".into(),
                nullable,
            },
        )
        .is_some()
    {
        return Err(INVALID);
    }
    Ok(())
}

struct Plan {
    columns: HashMap<String, Column>,
    parameters: Vec<Sql>,
    remaining: usize,
    text_bytes: usize,
}
impl Plan {
    fn column(&self, v: &Value) -> Result<&Column> {
        self.columns.get(text(v)?).ok_or(INVALID)
    }

    fn predicate(&mut self, node: &Value, depth: usize) -> Result<String> {
        if depth > 16 || self.remaining == 0 {
            return Err(INVALID);
        }
        self.remaining -= 1;
        if let Data::Record(name, values) = &node.data
            && name == "!swift:Combine"
        {
            let op = match text(&values[0].1)? {
                "and" => " AND ",
                "or" => " OR ",
                _ => return Err(INVALID),
            };
            let children = list(&values[1].1)?;
            if children.is_empty() {
                return Err(INVALID);
            }
            let parts = children
                .iter()
                .map(|child| self.predicate(child, depth + 1))
                .collect::<Result<Vec<_>>>()?;
            return Ok(format!("({})", parts.join(op)));
        }
        let f = fields(node, "!swift:Compare")?;
        let col = self.column(&f[0].1)?;
        let expr = col.expression.clone();
        let op = text(&f[1].1)?;
        let value = &f[2].1;
        if matches!(value.data, Data::Nothing) {
            return match op {
                "equal" => Ok(format!("{expr} IS NULL")),
                "notEqual" => Ok(format!("{expr} IS NOT NULL")),
                _ => Err(INVALID),
            };
        }
        let operator = match op {
            "equal" => "=",
            "notEqual" => "<>",
            "less" => "<",
            "atMost" => "<=",
            "greater" => ">",
            "atLeast" => ">=",
            _ => return Err(INVALID),
        };
        let parameter = match (col.kind.as_str(), &value.data) {
            ("integer", _) => Sql::Integer(integer(value)?),
            ("number", Data::Number(n)) => {
                Sql::Real(n.to_f64().filter(|x| x.is_finite()).ok_or(INVALID)?)
            }
            ("string", Data::Text(s)) => {
                self.text_bytes += s.len();
                if self.text_bytes > MAX_BYTES {
                    return Err(INVALID);
                }
                Sql::Text(s.clone())
            }
            ("boolean", Data::Boolean(b)) if matches!(op, "equal" | "notEqual") => {
                Sql::Integer(i64::from(*b))
            }
            _ => return Err(INVALID),
        };
        self.parameters.push(parameter);
        Ok(format!("{expr} {operator} ?"))
    }
}

fn read(row: &rusqlite::Row<'_>, index: usize, col: &Column) -> Result<Arc<Value>> {
    use rusqlite::types::ValueRef;
    let value = match (col.kind.as_str(), row.get_ref(index).map_err(|_| STORAGE)?) {
        (_, ValueRef::Null) if col.nullable => Data::Nothing,
        ("boolean", ValueRef::Integer(b @ 0..=1)) => Data::Boolean(b == 1),
        ("integer", ValueRef::Integer(n)) => Data::Number(BigRational::from_integer(n.into())),
        ("number", ValueRef::Real(n)) => Data::Number(BigRational::from_float(n).ok_or(STORAGE)?),
        ("string", ValueRef::Text(s)) => {
            Data::Text(std::str::from_utf8(s).map_err(|_| STORAGE)?.to_string())
        }
        _ => return Err(STORAGE),
    };
    Ok(make(value, 0))
}

fn build<'a>(
    plan: &mut Plan,
    args: &'a [(String, Arc<Value>)],
    from: &str,
    constrained: bool,
    joined: usize,
) -> Result<(String, Vec<&'a str>)> {
    let mut seen = HashSet::new();
    let selected = list(&args[0].1)?
        .iter()
        .map(|item| {
            let name = text(item)?;
            if !seen.insert(name) {
                return Err(INVALID);
            }
            Ok(name)
        })
        .collect::<Result<Vec<_>>>()?;
    if selected.is_empty() {
        return Err(INVALID);
    }
    let projection = selected
        .iter()
        .map(|key| {
            plan.columns
                .get(*key)
                .map(|c| c.expression.as_str())
                .ok_or(INVALID)
        })
        .collect::<Result<Vec<_>>>()?;
    let mut sql = format!("SELECT {}{from}", projection.join(","));
    if !matches!(args[1].1.data, Data::Nothing) {
        sql.push_str(if constrained { " AND " } else { " WHERE " });
        sql.push_str(&plan.predicate(&args[1].1, 0)?);
    }
    let mut order = Vec::new();
    for item in list(&args[2].1)? {
        let f = fields(item, "!swift:Order")?;
        let col = plan.column(&f[0].1)?;
        let direction = match text(&f[1].1)? {
            "ascending" => "ASC",
            "descending" => "DESC",
            _ => return Err(INVALID),
        };
        order.push(format!("{} {direction}", col.expression));
    }
    order.push("t.id ASC".into());
    for index in 1..=joined {
        order.push(format!("j{index}.id ASC"));
    }
    let limit = integer(&args[3].1)?;
    let offset = integer(&args[4].1)?;
    if !(1..=1000).contains(&limit) || !(0..=1_000_000).contains(&offset) {
        return Err(INVALID);
    }
    sql.push_str(&format!(" ORDER BY {} LIMIT ? OFFSET ?", order.join(",")));
    plan.parameters
        .extend([Sql::Integer(limit), Sql::Integer(offset)]);
    Ok((sql, selected))
}

fn table_query<'a>(
    table: &Table,
    query: &'a Value,
    mut metadata: impl FnMut(&str, &str, &str, &str) -> Result<Json>,
    postgres: bool,
) -> Result<(Plan, String, Vec<&'a str>)> {
    let args = fields(query, "!swift:Query")?;
    let mut plan = Plan {
        columns: HashMap::new(),
        parameters: vec![],
        remaining: 128,
        text_bytes: 0,
    };
    columns(&table.schema, "t", "", false, &mut plan.columns)?;
    let mut from = format!(" FROM {} AS t", table.name);
    let joins = match &args[5].1.data {
        Data::Nothing => &[][..],
        Data::List(items) if (1..=8).contains(&items.len()) => items.as_slice(),
        Data::List(_) => return Err(INVALID),
        _ => std::slice::from_ref(&args[5].1),
    };
    let mut current = table.name.strip_prefix("hydro_").ok_or(STORAGE)?.to_owned();
    let mut references = table.references.clone();
    let mut alias = "t".to_owned();
    let mut prefix = String::new();
    let mut nullable = false;
    for (index, edge) in joins.iter().enumerate() {
        let join = fields(edge, "!swift:Join")?;
        let reference = text(&join[0].1)?;
        let kind = match text(&join[1].1)? {
            "left" => {
                nullable = true;
                "LEFT"
            }
            "inner" => "INNER",
            _ => return Err(INVALID),
        };
        let reverse = reference.split_once('.');
        let (target, field) = match reverse {
            Some((child, field)) => (child.to_ascii_lowercase(), field),
            None => (references.get(reference).ok_or(INVALID)?.clone(), reference),
        };
        super::table::identifier(&target).map_err(|_| INVALID)?;
        super::table::identifier(field).map_err(|_| INVALID)?;
        let (child, parent) = if reverse.is_some() {
            (&target, &current)
        } else {
            (&current, &target)
        };
        let model = metadata(&target, child, parent, field)?;
        let next = format!("j{}", index + 1);
        let condition = if reverse.is_some() {
            if model["references"][field].as_str() != Some(current.as_str()) {
                return Err(INVALID);
            }
            prefix.push_str("child_");
            format!("{alias}.id={next}.\"{field}\"")
        } else {
            prefix.push_str("parent_");
            format!("{alias}.\"{field}\"={next}.id")
        };
        columns(&model["model"], &next, &prefix, nullable, &mut plan.columns)?;
        from.push_str(&format!(
            " {kind} JOIN hydro_{target} AS {next} ON {condition}"
        ));
        references = match model.get("references") {
            Some(refs) => serde_json::from_value(refs.clone()).map_err(|_| STORAGE)?,
            None => HashMap::new(),
        };
        current = target;
        alias = next;
    }
    if postgres {
        for column in plan.columns.values_mut() {
            if column.kind == "boolean" {
                column.expression.push_str("::integer::bigint");
            }
        }
    }
    let (sql, selected) = build(&mut plan, args, &from, false, joins.len())?;
    Ok((plan, sql, selected))
}

pub(super) fn execute(db: &Connection, table: &Table, query: &Value) -> Result<(u16, Arc<Value>)> {
    let (plan, sql, selected) = table_query(
        table,
        query,
        |target, child, parent, field| {
            let metadata: String = db
                .query_row(
                    "SELECT model FROM swift_tables WHERE name=?1",
                    [target],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|_| STORAGE)?
                .ok_or(INVALID)?;
            let foreign_key = db
                .query_row(
                    r#"SELECT EXISTS(SELECT 1 FROM pragma_foreign_key_list(?1)
                WHERE "from"=?2 AND "table"=?3 AND "to"='id')"#,
                    rusqlite::params![format!("hydro_{child}"), field, format!("hydro_{parent}")],
                    |row| row.get::<_, bool>(0),
                )
                .map_err(|_| STORAGE)?;
            if !foreign_key {
                return Err(INVALID);
            }
            serde_json::from_str(&metadata).map_err(|_| STORAGE)
        },
        false,
    )?;
    let mut statement = db.prepare(&sql).map_err(|_| STORAGE)?;
    let mut rows = statement
        .query(params_from_iter(plan.parameters.iter()))
        .map_err(|_| STORAGE)?;
    let mut results = Vec::new();
    let mut bytes = 0usize;
    while let Some(row) = rows.next().map_err(|_| STORAGE)? {
        let data = selected
            .iter()
            .enumerate()
            .map(|(i, &key)| Ok((key.to_owned(), read(row, i, &plan.columns[key])?)))
            .collect::<Result<Vec<_>>>()?;
        for (_, field) in &data {
            if let Data::Text(text) = &field.data {
                bytes += text.len();
                if bytes > MAX_BYTES {
                    return Err(413);
                }
            }
        }
        results.push(make(Data::Record("Row".into(), data), 0));
    }
    Ok((200, make(Data::List(results), 0)))
}

#[cfg(feature = "postgres")]
pub(super) mod pg {
    use super::*;
    use postgres::{Client, types::ToSql};

    pub struct Select {
        sql: String,
        collection: bool,
        values: Vec<Sql>,
        columns: Vec<(String, Column)>,
    }

    pub fn compile(schema: &Json, query: &Value) -> Result<Select> {
        let args = fields(query, "!swift:Query")?;
        if !matches!(args[5].1.data, Data::Nothing) {
            return Err(INVALID);
        }
        let mut plan = Plan {
            columns: HashMap::new(),
            parameters: Vec::new(),
            remaining: 128,
            text_bytes: 0,
        };
        columns(schema, "t", "", false, &mut plan.columns).map_err(|_| INVALID)?;
        for (name, col) in &mut plan.columns {
            if name == "id" {
                continue;
            }
            let cast = match col.kind.as_str() {
                "integer" => "bigint",
                "number" => "double precision",
                "boolean" => "boolean::integer::bigint",
                "string" => "text",
                _ => return Err(INVALID),
            };
            col.expression = format!("(t.payload->>'{name}')::{cast}");
        }
        let (template, selected) = build(
            &mut plan,
            args,
            " FROM swift_documents AS t WHERE t.collection = $1",
            true,
            0,
        )?;
        Ok(select(plan, template, selected, true))
    }

    pub fn relational(db: &mut Client, table: &Table, query: &Value) -> Result<Select> {
        let (plan, template, selected) = table_query(
            table,
            query,
            |target, child, parent, field| {
                let row = db
                    .query_opt(
                        "SELECT model FROM swift_relations WHERE name=$1",
                        &[&target],
                    )
                    .map_err(|_| STORAGE)?
                    .ok_or(INVALID)?;
                let model: Json = row.try_get(0).map_err(|_| STORAGE)?;
                let key=db.query_one("SELECT EXISTS(SELECT 1 FROM information_schema.referential_constraints r
                JOIN information_schema.key_column_usage k ON k.constraint_catalog=r.constraint_catalog AND k.constraint_schema=r.constraint_schema AND k.constraint_name=r.constraint_name
                JOIN information_schema.constraint_column_usage p ON p.constraint_catalog=r.constraint_catalog AND p.constraint_schema=r.constraint_schema AND p.constraint_name=r.constraint_name
                WHERE k.table_schema=current_schema() AND p.table_schema=current_schema() AND k.table_name=$1 AND k.column_name=$2 AND p.table_name=$3 AND p.column_name='id')",
                &[&format!("hydro_{child}"),&field,&format!("hydro_{parent}")]).map_err(|_|STORAGE)?;
                if !key.try_get::<_, bool>(0).map_err(|_| STORAGE)? {
                    return Err(INVALID);
                }
                Ok(model)
            },
            true,
        )?;
        Ok(select(plan, template, selected, false))
    }

    fn select(mut plan: Plan, template: String, selected: Vec<&str>, collection: bool) -> Select {
        // The shared builder emits placeholders only for operands. Column names
        // are restricted to ASCII identifiers and cannot contain '?'.
        let mut sql = String::with_capacity(template.len());
        for (index, part) in template.split('?').enumerate() {
            if index > 0 {
                sql.push_str(&format!("${}", index + usize::from(collection)));
            }
            sql.push_str(part);
        }
        let columns = selected
            .into_iter()
            .map(|name| (name.to_owned(), plan.columns.remove(name).unwrap()))
            .collect();
        Select {
            sql,
            collection,
            values: plan.parameters,
            columns,
        }
    }

    impl Select {
        pub fn run(self, db: &mut Client, collection: &str) -> Result<Arc<Value>> {
            let mut parameters: Vec<&(dyn ToSql + Sync)> = vec![];
            if self.collection {
                parameters.push(&collection);
            }
            for value in &self.values {
                parameters.push(match value {
                    Sql::Integer(n) => n,
                    Sql::Real(n) => n,
                    Sql::Text(s) => s,
                    _ => return Err(INVALID),
                });
            }
            let mut results = Vec::new();
            let mut bytes = 0usize;
            let mut rows = db.query_raw(&self.sql, parameters).map_err(|_| STORAGE)?;
            use postgres::fallible_iterator::FallibleIterator;
            while let Some(row) = rows.next().map_err(|_| STORAGE)? {
                let mut values = Vec::with_capacity(self.columns.len());
                for (i, (name, col)) in self.columns.iter().enumerate() {
                    let value = match col.kind.as_str() {
                        "integer" => row
                            .try_get::<_, Option<i64>>(i)
                            .map_err(|_| STORAGE)?
                            .map(|n| Data::Number(BigRational::from_integer(n.into()))),
                        "boolean" => row
                            .try_get::<_, Option<i64>>(i)
                            .map_err(|_| STORAGE)?
                            .map(|n| Data::Boolean(n != 0)),
                        "number" => row
                            .try_get::<_, Option<f64>>(i)
                            .map_err(|_| STORAGE)?
                            .map(|n| BigRational::from_float(n).map(Data::Number).ok_or(STORAGE))
                            .transpose()?,
                        "string" => {
                            let text = row.try_get::<_, Option<String>>(i).map_err(|_| STORAGE)?;
                            bytes += text.as_ref().map_or(0, String::len);
                            if bytes > MAX_BYTES {
                                return Err(413);
                            }
                            text.map(Data::Text)
                        }
                        _ => return Err(STORAGE),
                    };
                    if value.is_none() && !col.nullable {
                        return Err(STORAGE);
                    }
                    values.push((name.clone(), make(value.unwrap_or(Data::Nothing), 0)));
                }
                results.push(make(Data::Record("Row".into(), values), 0));
            }
            Ok(make(Data::List(results), 0))
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn record(name: &str, args: Vec<Arc<Value>>) -> Arc<Value> {
        make(
            Data::Record(
                name.into(),
                args.into_iter()
                    .map(|value| (String::new(), value))
                    .collect(),
            ),
            0,
        )
    }

    fn num(n: i64) -> Arc<Value> {
        make(Data::Number(BigRational::from_integer(n.into())), 0)
    }

    #[test]
    fn nullable_join_and_rejected_identifiers() {
        let db = Connection::open(":memory:").unwrap();
        db.execute_batch(
            "CREATE TABLE hydro_items(id INTEGER PRIMARY KEY, parentId INTEGER REFERENCES hydro_parent(id));
            CREATE TABLE hydro_parent(id INTEGER PRIMARY KEY, title TEXT);
            CREATE TABLE swift_tables(name TEXT,model TEXT);
            INSERT INTO hydro_parent VALUES(1,'Title');
            INSERT INTO hydro_items VALUES(1,NULL),(2,1);",
        )
        .unwrap();
        let schema = serde_json::json!({"properties":{"title":{"type":"string"}}});
        db.execute(
            "INSERT INTO swift_tables VALUES('parent',?1)",
            [serde_json::json!({"model":schema}).to_string()],
        )
        .unwrap();
        let table = Table {
            name: "hydro_items".into(),
            schema: serde_json::json!({"properties":{"parentId":{"anyOf":[{"type":"integer"},{"type":"null"}]}}}),
            references: HashMap::from([("parentId".into(), "parent".into())]),
        };
        let query = |column: &str, kind: &str| {
            record(
                "!swift:Query",
                vec![
                    make(Data::List(vec![string("id"), string(column)]), 0),
                    make(Data::Nothing, 0),
                    make(Data::List(vec![]), 0),
                    num(2),
                    num(0),
                    record("!swift:Join", vec![string("parentId"), string(kind)]),
                ],
            )
        };
        for (kind, expected) in [
            (
                "left",
                serde_json::json!([{"id":1,"parent_title":null},{"id":2,"parent_title":"Title"}]),
            ),
            (
                "inner",
                serde_json::json!([{"id":2,"parent_title":"Title"}]),
            ),
        ] {
            let rows = execute(&db, &table, &query("parent_title", kind))
                .unwrap()
                .1;
            assert_eq!(model::encode(&rows).unwrap(), expected);
        }
        assert_eq!(
            execute(&db, &table, &query("title; DROP TABLE hydro_items", "left")).unwrap_err(),
            422
        );
    }
}
