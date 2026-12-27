//! One PostgreSQL connection per open collection. Keep the synchronous
//! driver's internal executor outside Tokio and send only validated JSON.
use super::*;
use postgres::{Client, NoTls};
use serde_json::Value as Json;
use std::{
    sync::mpsc::{SyncSender, sync_channel},
    thread::JoinHandle,
};

enum Rows {
    Documents(Vec<(i64, Json)>),
    Projection(Arc<Value>),
}
type Job = (Query, SyncSender<Result<Rows, u16>>);
enum Query {
    Select(query::pg::Select),
    Add(Vec<Json>),
    Get(i64),
    Replace(i64, Json),
    Delete(i64),
    Page(i64, i64),
}
#[derive(Debug)]
pub(super) struct Database {
    schema: Json,
    sender: Option<SyncSender<Job>>,
    worker: Option<JoinHandle<()>>,
}
impl Drop for Database {
    fn drop(&mut self) {
        drop(self.sender.take());
        if let Some(thread) = self.worker.take() {
            let _ = thread.join();
        }
    }
}
fn connect(name: &str, schema: &Json) -> Result<Client, String> {
    let settings = std::env::var("ZPP_SWIFT_POSTGRES")
        .map_err(|_| "set ZPP_SWIFT_POSTGRES to a local connection configuration")?;
    let mut config = settings
        .parse::<postgres::Config>()
        .map_err(|_| "invalid PostgreSQL configuration")?;
    if config
        .get_hosts()
        .iter()
        .any(|host| matches!(host,postgres::config::Host::Tcp(h) if h!="127.0.0.1" && h!="::1"))
        || config.get_hostaddrs().iter().any(|ip| !ip.is_loopback())
    {
        return Err("this driver supports local PostgreSQL only".into());
    }
    config.connect_timeout(std::time::Duration::from_secs(5));
    let mut db = config
        .connect(NoTls)
        .map_err(|_| "PostgreSQL connection failed")?;
    let err = |_: postgres::Error| "PostgreSQL schema initialization failed";
    let mut tx = db.transaction().map_err(err)?;
    tx.batch_execute("SET statement_timeout='10s';
    CREATE TABLE IF NOT EXISTS swift_models(name TEXT PRIMARY KEY, model JSONB NOT NULL);
    CREATE TABLE IF NOT EXISTS swift_documents(id BIGSERIAL PRIMARY KEY, collection TEXT NOT NULL REFERENCES swift_models(name), payload JSONB NOT NULL);
    CREATE INDEX IF NOT EXISTS swift_documents_lookup ON swift_documents(collection,id)").map_err(err)?;
    tx.execute(
        "INSERT INTO swift_models(name,model) VALUES($1,$2) ON CONFLICT(name) DO NOTHING",
        &[&name, schema],
    )
    .map_err(err)?;
    let row = tx
        .query_one(
            "SELECT model=$2 FROM swift_models WHERE name=$1",
            &[&name, schema],
        )
        .map_err(err)?;
    if !row.get::<_, bool>(0) {
        return Err("PostgreSQL collection schema mismatch".into());
    }
    tx.commit().map_err(err)?;
    Ok(db)
}
fn run(db: &mut Client, name: &str, q: Query) -> Result<Rows, u16> {
    let err = |_: postgres::Error| 500u16;
    let rows=match q{
        Query::Select(select) => return select.run(db,name).map(Rows::Projection),
        Query::Add(items)=>{
            let mut tx=db.transaction().map_err(err)?;
            let insert=tx.prepare("INSERT INTO swift_documents(collection,payload) VALUES($1,$2) RETURNING id,payload").map_err(err)?;
            let mut rows=vec![];
            for v in items{rows.push(tx.query_one(&insert,&[&name,&v]).map_err(err)?)}
            tx.commit().map_err(err)?;
            rows
        }
        Query::Get(id)=>db.query("SELECT id,payload FROM swift_documents WHERE collection=$1 AND id=$2",&[&name,&id]).map_err(err)?,
        Query::Delete(id)=>{
            if db.execute("DELETE FROM swift_documents WHERE collection=$1 AND id=$2",&[&name,&id]).map_err(err)?==0{return Err(404)}
            vec![]
        }
        Query::Replace(id,v)=>db.query("UPDATE swift_documents SET payload=$3 WHERE collection=$1 AND id=$2 RETURNING id,payload",&[&name,&id,&v]).map_err(err)?,
        Query::Page(cursor,limit)=>db.query("SELECT id,payload FROM swift_documents WHERE collection=$1 AND id>$2 ORDER BY id LIMIT $3",&[&name,&cursor,&limit]).map_err(err)?,
    };
    rows.iter()
        .map(|r| Ok((r.try_get(0).map_err(err)?, r.try_get(1).map_err(err)?)))
        .collect::<Result<Vec<_>, _>>()
        .map(Rows::Documents)
}
// Opening stores inside a callback must not create unlimited driver threads.
static CONNECTIONS: Semaphore = Semaphore::const_new(32);

impl Database {
    pub fn open(name: &str, prototype: Arc<Value>) -> Result<Store, String> {
        let schema = model::schema(&prototype)?;
        if name.is_empty()
            || name.len() > 63
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err("invalid PostgreSQL collection name".into());
        }
        let name = name.to_owned();
        let (sender, rx) = sync_channel::<Job>(1);
        let (startup, ready) = sync_channel(1);
        let capacity = CONNECTIONS
            .try_acquire()
            .map_err(|_| "PostgreSQL connection limit reached")?;
        let saved_schema = schema.clone();
        let worker = std::thread::Builder::new()
            .name("swift-postgres".into())
            .spawn(move || {
                let _capacity = capacity;
                let mut db = match connect(&name, &schema) {
                    Ok(db) => db,
                    Err(e) => {
                        let _ = startup.send(Err(e));
                        return;
                    }
                };
                let _ = startup.send(Ok(()));
                while let Ok((q, reply)) = rx.recv() {
                    let _ = reply.send(run(&mut db, &name, q));
                }
            })
            .map_err(|e| e.to_string())?;
        let pg = Self {
            schema: saved_schema,
            sender: Some(sender),
            worker: Some(worker),
        };
        ready.recv().map_err(|_| "database worker exited")??;
        Ok(Store {
            backend: Backend::Postgres(pg),
            prototype,
        })
    }
    pub fn execute(
        &self,
        store: &Store,
        op: StoreOp,
        a: &Value,
        b: &Value,
    ) -> Result<(u16, Arc<Value>), u16> {
        let number = |v: &Value| match &v.data {
            Data::Number(n) if n.is_integer() => n.to_integer().to_i64().ok_or(422u16),
            _ => Err(422u16),
        };
        let payload = |v: &Value| store.validated(v);
        let q = match op {
            StoreOp::Query => Query::Select(query::pg::compile(&self.schema, a)?),
            StoreOp::Open => return Err(500),
            StoreOp::Insert => Query::Add(vec![payload(a)?]),
            StoreOp::Batch => {
                let Data::List(items) = &a.data else {
                    return Err(422);
                };
                if !(1..=1000).contains(&items.len()) {
                    return Err(422);
                }
                Query::Add(items.iter().map(|v| payload(v)).collect::<Result<_, _>>()?)
            }
            StoreOp::Replace => Query::Replace(number(a)?, payload(b)?),
            StoreOp::Get => Query::Get(number(a)?),
            StoreOp::Delete => Query::Delete(number(a)?),
            StoreOp::All => Query::Page(0, 100),
            StoreOp::Page => {
                let (cursor, limit) = (number(a)?, number(b)?);
                if cursor < 0 || !(1..=1000).contains(&limit) {
                    return Err(422);
                }
                Query::Page(cursor, limit)
            }
        };
        let (reply, rx) = sync_channel(1);
        self.sender
            .as_ref()
            .ok_or(500u16)?
            .send((q, reply))
            .map_err(|_| 500u16)?;
        let rows = rx.recv().map_err(|_| 500u16)??;
        let rows = match rows {
            Rows::Projection(value) => return Ok((200, value)),
            Rows::Documents(rows) => rows,
        };
        let mut entries = rows
            .into_iter()
            .map(|(id, json)| store.entry_json(id, &json))
            .collect::<Result<Vec<_>, _>>()?;
        let status = if matches!(op, StoreOp::Insert | StoreOp::Batch) {
            201
        } else {
            200
        };
        match op {
            StoreOp::Delete => Ok((204, make(Data::Nothing, 0))),
            StoreOp::All | StoreOp::Page | StoreOp::Batch => {
                Ok((status, make(Data::List(entries), 0)))
            }
            _ => Ok((status, entries.pop().ok_or(404u16)?)),
        }
    }
}
