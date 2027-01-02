//! SQLite document collections and relational tables. SQLite operations lease one connection for their full lifetime.
#[cfg(feature = "postgres")]
mod pg;
mod pool;
mod query;
mod table;
use super::*;
use abi::StoreOp;
use rusqlite::{Connection, OptionalExtension, params};

#[derive(Debug)]
enum Backend {
    Sqlite(Box<(pool::SqlitePool, table::Statements)>),
    #[cfg(feature = "postgres")]
    Postgres(Box<pg::Database>),
}
#[derive(Debug)]
pub(crate) struct Store {
    backend: Backend,
    prototype: Arc<Value>,
}
impl PartialEq for Store {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

// Every physical connection, including idle ones, holds a process permit.
static CONNECTIONS: Semaphore = Semaphore::const_new(32);

#[derive(Debug)]
struct SqliteConnection {
    db: Connection,
    _capacity: tokio::sync::SemaphorePermit<'static>,
}

fn connect(path: &str) -> Result<SqliteConnection, String> {
    let capacity = CONNECTIONS
        .try_acquire()
        .map_err(|_| "SQLite connection limit reached")?;
    let db = Connection::open(path).map_err(|e| e.to_string())?;
    db.busy_timeout(std::time::Duration::from_secs(5))
        .map_err(|e| e.to_string())?;
    Ok(SqliteConnection {
        db,
        _capacity: capacity,
    })
}

fn db_error(e: rusqlite::Error) -> u16 {
    match e.sqlite_error_code() {
        Some(rusqlite::ErrorCode::ConstraintViolation) => 409u16,
        Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked) => 503u16,
        _ => 500u16,
    }
}

fn migration_parameters(f: &[(String, Arc<Value>)]) -> Result<(i64, Callback), String> {
    let (Data::Number(n), Data::Callback(upgrade @ Callback::Sync(_))) =
        (&f[0].1.data, &f[3].1.data)
    else {
        return Err("migration requires version and upgrade callback".into());
    };
    let version = n
        .to_integer()
        .to_i64()
        .filter(|v| n.is_integer() && *v > 1)
        .ok_or("migration version must be an integer greater than 1")?;
    Ok((version, *upgrade))
}

impl Store {
    fn open(path: &str, prototype: Arc<Value>) -> Result<Self, String> {
        let versioned = matches!(&prototype.data,Data::Record(name,_) if name=="!swift:Versioned");
        let prototype = if versioned {
            if path.starts_with("postgres:") {
                return Err("Versioned requires SQLite document storage".into());
            }
            let Data::Record(_, f) = &prototype.data else {
                unreachable!()
            };
            if matches!(&f[0].1.data,Data::Record(name,_) if name=="!swift:Table" || name=="!swift:Migration")
            {
                return Err("Versioned requires a document model".into());
            }
            f[0].1.clone()
        } else {
            prototype
        };
        if let Some(_name) = path.strip_prefix("postgres:") {
            #[cfg(feature = "postgres")]
            return pg::Database::open(_name, prototype);
            #[cfg(not(feature = "postgres"))]
            return Err("build the runtime with the postgres feature".into());
        }
        if let Data::Record(kind, f) = &prototype.data
            && kind == "!swift:Table"
        {
            return table::open(path, f);
        }
        let (prototype, migration) = match &prototype.data {
            Data::Record(kind, f) if kind == "!swift:Migration" => {
                let (version, upgrade) = migration_parameters(f)?;
                if matches!(&f[2].1.data,Data::Record(name,_) if name=="!swift:Table") {
                    return table::migrate(path, version, &f[1].1, &f[2].1, upgrade);
                }
                (f[2].1.clone(), Some((version, f[1].1.clone(), upgrade)))
            }
            _ => (prototype, None),
        };
        let schema = model::schema(&prototype)?.to_string();
        let mut db = connect(path)?;
        let tx = db
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS swift_schema(version INTEGER PRIMARY KEY, model TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS swift_records(id INTEGER PRIMARY KEY AUTOINCREMENT, payload TEXT NOT NULL);").map_err(|e|e.to_string())?;
        let mut statements = table::Statements::default();
        if versioned {
            let has_revision=tx.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('swift_records') WHERE name='revision')",[],|r|r.get::<_,bool>(0)).map_err(|e|e.to_string())?;
            if !has_revision {
                tx.execute_batch("ALTER TABLE swift_records ADD COLUMN revision INTEGER NOT NULL DEFAULT 1 CHECK(revision>0)").map_err(|e|e.to_string())?;
            }
            // Older clients can still write through the unversioned store.
            // Their updates must invalidate outstanding conditional writes.
            tx.execute_batch("CREATE TRIGGER IF NOT EXISTS swift_revision_update AFTER UPDATE OF payload ON swift_records
                WHEN NEW.revision=OLD.revision BEGIN
                    UPDATE swift_records SET revision=revision+1 WHERE id=NEW.id;
                END;").map_err(|e|e.to_string())?;
            statements.versioned = true;
            statements.fetch = "SELECT payload,revision FROM swift_records WHERE id=?1".into();
            statements.page =
                "SELECT id,payload,revision FROM swift_records WHERE id>?1 ORDER BY id LIMIT ?2"
                    .into();
        }
        let saved: Option<(i64, String)> = tx
            .query_row(
                "SELECT version,model FROM swift_schema ORDER BY version DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let target = migration.as_ref().map_or(1, |m| m.0);
        match saved {
            None => {
                tx.execute(
                    "INSERT INTO swift_schema VALUES(?1,?2)",
                    params![target, schema],
                )
                .map_err(|e| e.to_string())?;
            }
            Some((version, old)) if old == schema && (migration.is_none() || version == target) => {
            }
            Some((version, old)) => {
                let Some((next, prior, upgrade)) = migration else {
                    return Err("store schema differs from the supplied prototype".into());
                };
                if version != next - 1
                    || model::schema(&prior)?
                        != serde_json::from_str::<serde_json::Value>(&old)
                            .map_err(|_| "invalid stored schema")?
                {
                    return Err(
                        "migration requires the immediately preceding version and matching schema"
                            .into(),
                    );
                }
                let mut cursor = 0i64;
                loop {
                    let row: Option<(i64, String)> = tx
                        .query_row(
                            "SELECT id,payload FROM swift_records WHERE id>?1 ORDER BY id LIMIT 1",
                            [cursor],
                            |r| Ok((r.get(0)?, r.get(1)?)),
                        )
                        .optional()
                        .map_err(|e| e.to_string())?;
                    let Some((id, raw)) = row else { break };
                    let json = serde_json::from_str(&raw).map_err(|_| "invalid stored JSON")?;
                    let original = model::decode(&prior, &json, vec![])
                        .map_err(|_| "stored row violates previous schema")?;
                    let updated = model::encode(&upgrade.call(&original))
                        .ok_or("invalid migration output")?;
                    let valid = model::decode(&prototype, &updated, vec![])
                        .map_err(|_| format!("migration failed validation for row {id}"))?;
                    let raw = model::encode(&valid)
                        .ok_or("invalid migrated record")?
                        .to_string();
                    tx.execute(
                        "UPDATE swift_records SET payload=?1 WHERE id=?2",
                        params![raw, id],
                    )
                    .map_err(|e| e.to_string())?;
                    cursor = id;
                }
                tx.execute(
                    "INSERT INTO swift_schema VALUES(?1,?2)",
                    params![target, schema],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(Self {
            backend: Backend::Sqlite(Box::new((
                pool::SqlitePool::new(path, db, false),
                statements,
            ))),
            prototype,
        })
    }
    fn entry(&self, id: i64, raw: &str, revision: Option<i64>) -> Result<Arc<Value>, u16> {
        let json = serde_json::from_str(raw).map_err(|_| 500u16)?;
        self.entry_with_revision(id, &json, revision)
    }
    fn validated(&self, v: &Value) -> Result<serde_json::Value, u16> {
        let json = model::encode(v).ok_or(422u16)?;
        let validated = model::decode(&self.prototype, &json, vec![]).map_err(|_| 422u16)?;
        model::encode(&validated).ok_or(422)
    }
    #[cfg(feature = "postgres")]
    fn entry_json(&self, id: i64, json: &serde_json::Value) -> Result<Arc<Value>, u16> {
        self.entry_with_revision(id, json, None)
    }

    fn entry_with_revision(
        &self,
        id: i64,
        json: &serde_json::Value,
        revision: Option<i64>,
    ) -> Result<Arc<Value>, u16> {
        let data = model::decode(&self.prototype, json, vec![]).map_err(|_| 500u16)?;
        let mut fields = vec![
            (
                "id".into(),
                make(Data::Number(BigRational::from_integer(id.into())), 0),
            ),
            ("value".into(), data),
        ];
        if let Some(revision) = revision {
            fields.push(("revision".into(), string(&format!("\"{revision}\""))));
        }
        Ok(make(Data::Record("Entry".into(), fields), 0))
    }

    fn execute(&self, op: StoreOp, a: &Value, b: &Value) -> Result<(u16, Arc<Value>), u16> {
        let (db, sql) = match &self.backend {
            Backend::Sqlite(pair) => pair.as_ref(),
            #[cfg(feature = "postgres")]
            Backend::Postgres(pg) => return pg.execute(self, op, a, b),
        };
        let mut lease = db.acquire(std::time::Duration::from_secs(5))?;
        let result = self.execute_sqlite(&mut lease.db, sql, op, a, b);
        if !lease.db.is_autocommit() {
            lease.discard();
        }
        result
    }

    fn execute_sqlite(
        &self,
        conn: &mut Connection,
        sql: &table::Statements,
        op: StoreOp,
        a: &Value,
        b: &Value,
    ) -> Result<(u16, Arc<Value>), u16> {
        let identifier = |v: &Value| match &v.data {
            Data::Number(n) if n.is_integer() => n.to_integer().to_i64().ok_or(422u16),
            _ => Err(422u16),
        };
        let id = || identifier(a);
        let revision = || {
            let Data::Record(name, fields) = &a.data else {
                return Err(428u16);
            };
            if name != "!swift:Revision" {
                return Err(428);
            }
            let id = identifier(&fields[0].1)?;
            let token = as_text(&fields[1].1).map_err(|_| 428u16)?;
            if token.is_empty() {
                return Err(428);
            }
            let number = token
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .and_then(|s| s.parse::<i64>().ok())
                .filter(|n| *n > 0 && format!("\"{n}\"") == token)
                .ok_or(422u16)?;
            Ok((id, number))
        };
        let payload = |v: &Value| self.validated(v).map(|j| j.to_string());
        match op {
            StoreOp::Batch => {
                let Data::List(items) = &a.data else {
                    return Err(422);
                };
                if items.is_empty() || items.len() > 1000 {
                    return Err(422);
                }
                let tx = conn.transaction().map_err(db_error)?;
                let mut inserted = vec![];
                for item in items {
                    let raw = payload(item)?;
                    tx.execute(&sql.insert, [&raw]).map_err(db_error)?;
                    inserted.push(self.entry(
                        tx.last_insert_rowid(),
                        &raw,
                        sql.versioned.then_some(1),
                    )?);
                }
                tx.commit().map_err(db_error)?;
                Ok((201, make(Data::List(inserted), 0)))
            }
            StoreOp::Insert => {
                let raw = payload(a)?;
                let tx = conn.transaction().map_err(db_error)?;
                tx.execute(&sql.insert, [&raw]).map_err(db_error)?;
                let entry = self.entry(tx.last_insert_rowid(), &raw, sql.versioned.then_some(1))?;
                tx.commit().map_err(db_error)?;
                Ok((201, entry))
            }
            StoreOp::Get => {
                let id = id()?;
                let (raw, revision): (String, Option<i64>) = conn
                    .query_row(&sql.fetch, [id], |r| {
                        Ok((
                            r.get(0)?,
                            if sql.versioned { Some(r.get(1)?) } else { None },
                        ))
                    })
                    .optional()
                    .map_err(db_error)?
                    .ok_or(404u16)?;
                Ok((200, self.entry(id, &raw, revision)?))
            }
            StoreOp::Replace if sql.versioned => {
                let (id, expected) = revision()?;
                let raw = payload(b)?;
                let tx = conn.transaction().map_err(db_error)?;
                let updated=tx.query_row("UPDATE swift_records SET payload=?1,revision=revision+1 WHERE id=?2 AND revision=?3 RETURNING revision",params![raw,id,expected],|r|r.get::<_,i64>(0)).optional().map_err(db_error)?.ok_or(412u16)?;
                let entry = self.entry(id, &raw, Some(updated))?;
                tx.commit().map_err(db_error)?;
                Ok((200, entry))
            }
            StoreOp::Delete if sql.versioned => {
                let (id, expected) = revision()?;
                if conn
                    .execute(
                        "DELETE FROM swift_records WHERE id=?1 AND revision=?2",
                        params![id, expected],
                    )
                    .map_err(db_error)?
                    == 0
                {
                    return Err(412);
                }
                Ok((204, make(Data::Nothing, 0)))
            }
            StoreOp::Replace => {
                let id = id()?;
                let raw = payload(b)?;
                let tx = conn.transaction().map_err(db_error)?;
                if tx
                    .execute(&sql.replace, params![raw, id])
                    .map_err(db_error)?
                    == 0
                {
                    return Err(404);
                }
                let entry = self.entry(id, &raw, None)?;
                tx.commit().map_err(db_error)?;
                Ok((200, entry))
            }
            StoreOp::Delete => {
                if conn.execute(&sql.delete, [id()?]).map_err(db_error)? == 0 {
                    return Err(404);
                }
                Ok((204, make(Data::Nothing, 0)))
            }
            StoreOp::All | StoreOp::Page => {
                let (cursor, limit) = if op == StoreOp::Page {
                    let Data::Number(n) = &b.data else {
                        return Err(422);
                    };
                    (
                        Some(id()?).filter(|n| *n >= 0).ok_or(422u16)?,
                        n.to_integer()
                            .to_i64()
                            .filter(|l| n.is_integer() && (1..=1000).contains(l))
                            .ok_or(422u16)?,
                    )
                } else {
                    (0, 100)
                };
                let mut stmt = conn.prepare(&sql.page).map_err(db_error)?;
                let mut rows = stmt.query([cursor, limit]).map_err(db_error)?;
                let mut list = vec![];
                while let Some(row) = rows.next().map_err(db_error)? {
                    list.push(self.entry(
                        row.get(0).map_err(db_error)?,
                        &row.get::<_, String>(1).map_err(db_error)?,
                        if sql.versioned {
                            Some(row.get(2).map_err(db_error)?)
                        } else {
                            None
                        },
                    )?)
                }
                Ok((200, make(Data::List(list), 0)))
            }
            StoreOp::Query => query::execute(conn, sql.table.as_ref().ok_or(422u16)?, a),
            StoreOp::Open => Err(500),
        }
    }
}

// SAFETY: operation and live borrowed arguments are supplied by LLVM lowering.
#[unsafe(no_mangle)]
unsafe extern "C" fn hydrogen_swift_store_v1(
    op: StoreOp,
    store: *const Value,
    a: *const Value,
    b: *const Value,
    line: u32,
) -> *const Value {
    if op == StoreOp::Open {
        return put(
            Data::Store(Box::new(
                Store::open(text(value(store), line), owned(a)).unwrap_or_else(|e| fail(line, e)),
            )),
            line,
        );
    }
    let Data::Store(s) = &value(store).data else {
        fail(line, "expected an open store")
    };
    let (status, body) = s.execute(op, value(a), value(b)).unwrap_or_else(|code| {
        (
            code,
            string(match code {
                404 => "Not found",
                409 => "Record conflicts with a database constraint",
                412 => "Record changed. Refresh and try again.",
                428 => "If-Match required",
                422 => "Invalid record",
                503 => "Storage busy",
                _ => "Storage error",
            }),
        )
    });
    put(
        Data::Record(
            "!swift:Response".into(),
            vec![
                (
                    "status".into(),
                    make(Data::Number(BigRational::from_integer(status.into())), line),
                ),
                ("body".into(), body),
            ],
        ),
        line,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn num(n: i64) -> Arc<Value> {
        make(Data::Number(BigRational::from_integer(n.into())), 0)
    }
    unsafe extern "C" fn upgrade(input: *const Value) -> *const Value {
        let Data::Text(s) = &value(input).data else {
            return std::ptr::null();
        };
        Arc::into_raw(num(s.len() as i64))
    }
    unsafe extern "C" fn broken(input: *const Value) -> *const Value {
        if matches!(&value(input).data,Data::Text(s) if s=="second") {
            return std::ptr::null();
        }
        Arc::into_raw(num(1))
    }
    fn migration(f: Handler) -> Arc<Value> {
        make(
            Data::Record(
                "!swift:Migration".into(),
                vec![
                    ("version".into(), num(2)),
                    ("previous".into(), string("")),
                    ("model".into(), num(0)),
                    ("upgrade".into(), make(Data::Callback(Callback::Sync(f)), 0)),
                ],
            ),
            0,
        )
    }
    #[test]
    fn concurrent_inserts_keep_each_generated_id_with_its_own_payload() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("shared.db");
        let db = Store::open(file.to_str().unwrap(), string("")).unwrap();
        std::thread::scope(|scope| {
            for worker in 0..8 {
                let db = &db;
                scope.spawn(move || {
                    for index in 0..20 {
                        let text = format!("{worker}-{index}");
                        let (_, entry) = db
                            .execute(StoreOp::Insert, &string(&text), &NOTHING)
                            .unwrap();
                        let Data::Record(_, fields) = &entry.data else {
                            panic!("missing record")
                        };
                        let (_, saved) = db.execute(StoreOp::Get, &fields[0].1, &NOTHING).unwrap();
                        assert_eq!(saved, entry);
                    }
                });
            }
        });
        let (_, rows) = db.execute(StoreOp::Page, &num(0), &num(200)).unwrap();
        assert_eq!(model::encode(&rows).unwrap().as_array().unwrap().len(), 160);
    }

    #[test]
    fn conditional_updates_reject_stale_tokens_across_reopens_and_legacy_writes() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("revisions.db");
        let path = file.to_str().unwrap();
        let legacy = Store::open(path, string("")).unwrap();
        legacy
            .execute(StoreOp::Insert, &string("original"), &NOTHING)
            .unwrap();
        let versioned = || {
            make(
                Data::Record(
                    "!swift:Versioned".into(),
                    vec![("model".into(), string(""))],
                ),
                0,
            )
        };
        let token = |n: i64| {
            make(
                Data::Record(
                    "!swift:Revision".into(),
                    vec![
                        ("id".into(), num(1)),
                        ("token".into(), string(&format!("\"{n}\""))),
                    ],
                ),
                0,
            )
        };
        let store = Store::open(path, versioned()).unwrap();
        assert_eq!(
            store
                .execute(StoreOp::Replace, &num(1), &string("missing"))
                .unwrap_err(),
            428
        );
        legacy
            .execute(StoreOp::Replace, &num(1), &string("legacy update"))
            .unwrap();
        assert_eq!(
            store
                .execute(StoreOp::Delete, &token(1), &NOTHING)
                .unwrap_err(),
            412
        );
        let outcomes = std::thread::scope(|scope| {
            let attempts = (0..2)
                .map(|i| {
                    let store = &store;
                    let expected = token(2);
                    scope.spawn(move || {
                        store
                            .execute(StoreOp::Replace, &expected, &string(&format!("winner {i}")))
                            .map(|r| r.0)
                            .unwrap_or_else(|err| err)
                    })
                })
                .collect::<Vec<_>>();
            attempts
                .into_iter()
                .map(|h| h.join().unwrap())
                .collect::<Vec<_>>()
        });
        assert!(outcomes.contains(&200) && outcomes.contains(&412));
        drop(store);
        let reopened = Store::open(path, versioned()).unwrap();
        let (_, entry) = reopened.execute(StoreOp::Get, &num(1), &NOTHING).unwrap();
        let json = model::encode(&entry).unwrap();
        assert_eq!(json["revision"], "\"3\"");
        assert!(json["value"].as_str().unwrap().starts_with("winner"));
        assert_eq!(
            reopened
                .execute(StoreOp::Delete, &token(2), &NOTHING)
                .unwrap_err(),
            412
        );
        assert_eq!(
            reopened
                .execute(StoreOp::Delete, &token(3), &NOTHING)
                .unwrap()
                .0,
            204
        );
    }

    #[test]
    fn atomic_batches_and_cursor() {
        let db = Store::open(":memory:", string("")).unwrap();
        let batch = make(Data::List(vec![string("first"), num(1)]), 0);
        assert_eq!(
            db.execute(StoreOp::Batch, &batch, &NOTHING).unwrap_err(),
            422
        );
        let (_, empty) = db.execute(StoreOp::All, &NOTHING, &NOTHING).unwrap();
        assert_eq!(model::encode(&empty).unwrap(), serde_json::json!([]));
        let batch = make(Data::List(vec![string("first"), string("second")]), 0);
        db.execute(StoreOp::Batch, &batch, &NOTHING).unwrap();
        let (_, page) = db.execute(StoreOp::Page, &num(1), &num(1)).unwrap();
        assert_eq!(
            model::encode(&page).unwrap(),
            serde_json::json!([{"id":2,"value":"second"}])
        );
    }
    #[test]
    fn migration_rolls_back_and_reopens() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.db");
        let path = file.to_str().unwrap();
        let db = Store::open(path, string("")).unwrap();
        db.execute(
            StoreOp::Batch,
            &make(Data::List(vec![string("first"), string("second")]), 0),
            &NOTHING,
        )
        .unwrap();
        drop(db);
        assert!(Store::open(path, migration(broken)).is_err());
        let old = Store::open(path, string("")).unwrap();
        assert_eq!(
            model::encode(&old.execute(StoreOp::Get, &num(1), &NOTHING).unwrap().1).unwrap()["value"],
            "first"
        );
        drop(old);
        drop(Store::open(path, migration(upgrade)).unwrap());
        let db = Store::open(path, migration(upgrade)).unwrap();
        assert_eq!(
            model::encode(&db.execute(StoreOp::Get, &num(2), &NOTHING).unwrap().1).unwrap()["value"],
            6
        );
    }
}
