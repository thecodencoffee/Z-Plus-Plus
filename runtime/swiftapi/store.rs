//! Single-model SQLite document collection. All queries run on the callback worker.
use super::*;
use abi::StoreOp;
use rusqlite::{Connection, OptionalExtension, params};

#[derive(Debug)]
pub(crate) struct Store {
    db: Mutex<Connection>,
    prototype: Arc<Value>,
}
impl PartialEq for Store {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Store {
    fn open(path: &str, prototype: Arc<Value>) -> Result<Self, String> {
        let schema = model::schema(&prototype)?.to_string();
        let mut db = Connection::open(path).map_err(|e| e.to_string())?;
        let tx = db.transaction().map_err(|e| e.to_string())?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS swift_schema(version INTEGER PRIMARY KEY, model TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS swift_records(id INTEGER PRIMARY KEY AUTOINCREMENT, payload TEXT NOT NULL);").map_err(|e|e.to_string())?;
        tx.execute("INSERT OR IGNORE INTO swift_schema VALUES(1,?1)", [&schema])
            .map_err(|e| e.to_string())?;
        let saved: String = tx
            .query_row(
                "SELECT model FROM swift_schema ORDER BY version DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if saved != schema {
            return Err("store schema differs from the supplied prototype".into());
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(Self {
            db: Mutex::new(db),
            prototype,
        })
    }
    fn entry(&self, id: i64, raw: &str) -> Result<Arc<Value>, u16> {
        let json = serde_json::from_str(raw).map_err(|_| 500u16)?;
        let data = model::decode(&self.prototype, &json, vec![]).map_err(|_| 500u16)?;
        Ok(make(
            Data::Record(
                "Entry".into(),
                vec![
                    (
                        "id".into(),
                        make(Data::Number(BigRational::from_integer(id.into())), 0),
                    ),
                    ("value".into(), data),
                ],
            ),
            0,
        ))
    }
    fn execute(&self, op: StoreOp, a: &Value, b: &Value) -> Result<(u16, Arc<Value>), u16> {
        let conn = self.db.lock().map_err(|_| 500u16)?;
        let db_error = |_: rusqlite::Error| 500u16;
        let id = || match &a.data {
            Data::Number(n) if n.is_integer() => n.to_integer().to_i64().ok_or(422u16),
            _ => Err(422u16),
        };
        let payload = |v: &Value| {
            let json = model::encode(v).ok_or(422u16)?;
            model::decode(&self.prototype, &json, vec![]).map_err(|_| 422u16)?;
            Ok::<_, u16>(json.to_string())
        };
        match op {
            StoreOp::Insert => {
                let raw = payload(a)?;
                conn.execute("INSERT INTO swift_records(payload) VALUES(?1)", [&raw])
                    .map_err(db_error)?;
                Ok((201, self.entry(conn.last_insert_rowid(), &raw)?))
            }
            StoreOp::Get => {
                let id = id()?;
                let raw: String = conn
                    .query_row("SELECT payload FROM swift_records WHERE id=?1", [id], |r| {
                        r.get(0)
                    })
                    .optional()
                    .map_err(db_error)?
                    .ok_or(404u16)?;
                Ok((200, self.entry(id, &raw)?))
            }
            StoreOp::Replace => {
                let id = id()?;
                let raw = payload(b)?;
                if conn
                    .execute(
                        "UPDATE swift_records SET payload=?1 WHERE id=?2",
                        params![raw, id],
                    )
                    .map_err(db_error)?
                    == 0
                {
                    return Err(404);
                }
                Ok((200, self.entry(id, &raw)?))
            }
            StoreOp::Delete => {
                if conn
                    .execute("DELETE FROM swift_records WHERE id=?1", [id()?])
                    .map_err(db_error)?
                    == 0
                {
                    return Err(404);
                }
                Ok((204, make(Data::Nothing, 0)))
            }
            StoreOp::All => {
                let mut stmt = conn
                    .prepare("SELECT id,payload FROM swift_records ORDER BY id LIMIT 100")
                    .map_err(db_error)?;
                let mut rows = stmt.query([]).map_err(db_error)?;
                let mut list = vec![];
                while let Some(row) = rows.next().map_err(db_error)? {
                    list.push(self.entry(
                        row.get(0).map_err(db_error)?,
                        &row.get::<_, String>(1).map_err(db_error)?,
                    )?)
                }
                Ok((200, make(Data::List(list), 0)))
            }
            StoreOp::Open => Err(500),
        }
    }
}

// SAFETY: operation and live borrowed arguments are supplied by LLVM lowering.
#[unsafe(no_mangle)]
unsafe extern "C" fn z_swift_store_v1(
    op: StoreOp,
    store: *const Value,
    a: *const Value,
    b: *const Value,
    line: u32,
) -> *const Value {
    if op == StoreOp::Open {
        return put(
            Data::Store(
                Store::open(text(value(store), line), owned(a)).unwrap_or_else(|e| fail(line, e)),
            ),
            line,
        );
    }
    let Data::Store(s) = &value(store).data else {
        fail(line, "expected an open SQLite store")
    };
    let (status, body) = s.execute(op, value(a), value(b)).unwrap_or_else(|code| {
        (
            code,
            string(match code {
                404 => "Not found",
                422 => "Invalid record",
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
