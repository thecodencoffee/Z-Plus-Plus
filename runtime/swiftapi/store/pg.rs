//! One PostgreSQL connection per leased worker. Keep the synchronous
//! driver's internal executor outside Tokio and send only validated JSON.
use super::*;
use postgres::{Client, NoTls};
use serde_json::Value as Json;
use std::{
    sync::mpsc::{SyncSender, sync_channel},
    thread::JoinHandle,
    time::Duration,
};

enum Rows {
    Documents(Vec<(i64, Json)>),
    Projection(Arc<Value>),
}
type Job = (Query, SyncSender<(Result<Rows, u16>, bool)>);
enum Query {
    Select(query::pg::Select),
    Relational(Arc<Value>),
    Add(Vec<Json>),
    Get(i64),
    Replace(i64, Json),
    Delete(i64),
    Page(i64, i64),
}
#[derive(Debug)]
pub(super) struct Database {
    schema: Json,
    relation: Option<Arc<query::Table>>,
    name: String,
    workers: pool::Pool<Worker>,
    config: postgres::Config,
}
#[derive(Debug)]
struct Worker {
    sender: Option<SyncSender<Job>>,
    worker: Option<JoinHandle<()>>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        drop(self.sender.take());
        if let Some(thread) = self.worker.take() {
            let _ = thread.join();
        }
    }
}
fn configuration() -> Result<postgres::Config, String> {
    let settings = std::env::var("HYDRO_SWIFT_POSTGRES")
        .map_err(|_| "set HYDRO_SWIFT_POSTGRES to a local connection configuration")?;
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
    Ok(config)
}

struct Migration {
    version: i64,
    old: table::Layout,
    target: Arc<Value>,
    upgrade: Callback,
}

enum Startup {
    Check,
    Open,
    Upgrade(Box<Migration>),
}

fn connect(
    config: postgres::Config,
    name: &str,
    schema: &Json,
    startup: &Startup,
    relation: Option<&query::Table>,
) -> Result<Client, String> {
    let initialize = !matches!(startup, Startup::Check);
    let mut db = config
        .connect(NoTls)
        .map_err(|_| "PostgreSQL connection failed")?;
    let err = |_: postgres::Error| "PostgreSQL schema initialization failed";
    let mut tx = db.transaction().map_err(err)?;
    tx.batch_execute("SET statement_timeout='10s'")
        .map_err(err)?;
    if let Some(table) = relation {
        initialize_table(&mut tx, name, table, startup)?;
    } else {
        if initialize {
            tx.batch_execute("
    CREATE TABLE IF NOT EXISTS swift_models(name TEXT PRIMARY KEY, model JSONB NOT NULL);
    CREATE TABLE IF NOT EXISTS swift_documents(id BIGSERIAL PRIMARY KEY, collection TEXT NOT NULL REFERENCES swift_models(name), payload JSONB NOT NULL);
    CREATE INDEX IF NOT EXISTS swift_documents_lookup ON swift_documents(collection,id)").map_err(err)?;
            tx.execute(
                "INSERT INTO swift_models(name,model) VALUES($1,$2) ON CONFLICT(name) DO NOTHING",
                &[&name, schema],
            )
            .map_err(err)?;
        }
        let row = tx
            .query_one(
                "SELECT model=$2 FROM swift_models WHERE name=$1",
                &[&name, schema],
            )
            .map_err(err)?;
        if !row.get::<_, bool>(0) {
            return Err("PostgreSQL collection schema mismatch".into());
        }
    }
    tx.commit().map_err(err)?;
    Ok(db)
}
fn run(
    db: &mut Client,
    name: &str,
    q: Query,
    relation: Option<&query::Table>,
) -> Result<Rows, u16> {
    if let Some(table) = relation {
        return run_table(db, table, q);
    }

    let err = |_: postgres::Error| 500u16;
    let rows=match q{
        Query::Select(select) => return select.run(db,name).map(Rows::Projection),
        Query::Relational(_)=>return Err(422),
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
        let (layout, startup) = match &prototype.data {
            Data::Record(kind, fields) if kind == "!swift:Table" => {
                (Some(table::layout(fields)?), Startup::Open)
            }
            Data::Record(kind, fields) if kind == "!swift:Migration" => {
                let (version, upgrade) = migration_parameters(fields)?;
                let (target, old) = table::migration_layouts(&fields[1].1, &fields[2].1)?;
                let migration = Migration {
                    version,
                    old,
                    target: target.prototype.clone(),
                    upgrade,
                };
                (Some(target), Startup::Upgrade(Box::new(migration)))
            }
            _ => (None, Startup::Open),
        };
        let (prototype, relation) = if let Some(layout) = layout {
            let table = layout.sql.table.ok_or("missing table")?;
            if table.name != format!("hydro_{name}")
                || table.name.len() > 63
                || table.references.values().any(|target| target.len() > 59)
            {
                return Err("PostgreSQL table name must match the collection and fit 63 bytes including hydro_".into());
            }
            (layout.prototype, Some(Arc::new(table)))
        } else {
            (prototype, None)
        };
        let schema = model::schema(&prototype)?;
        if name.is_empty()
            || name.len() > 63
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err("invalid PostgreSQL collection name".into());
        }
        let name = name.to_owned();
        let config = configuration()?;
        let capacity = CONNECTIONS
            .try_acquire()
            .map_err(|_| "PostgreSQL connection limit reached")?;
        let first = Worker::open(
            config.clone(),
            name.clone(),
            schema.clone(),
            capacity,
            startup,
            relation.clone(),
        )?;
        let pg = Self {
            schema,
            name,
            workers: pool::Pool::new(first, pool::MAX_PER_STORE),
            relation,
            config,
        };
        Ok(Store {
            backend: Backend::Postgres(Box::new(pg)),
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
            StoreOp::Query if self.relation.is_some() => Query::Relational(make(
                match &a.data {
                    Data::Record(name, fields) => Data::Record(name.clone(), fields.clone()),
                    _ => return Err(422),
                },
                0,
            )),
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
        let mut worker =
            self.workers
                .acquire(Duration::from_secs(5), &CONNECTIONS, |capacity| {
                    Worker::open(
                        self.config.clone(),
                        self.name.clone(),
                        self.schema.clone(),
                        capacity,
                        Startup::Check,
                        self.relation.clone(),
                    )
                    .map_err(|_| 503u16)
                })?;
        let result = worker
            .sender
            .as_ref()
            .ok_or(500u16)?
            .send((q, reply))
            .map_err(|_| 500u16)
            .and_then(|_| rx.recv().map_err(|_| 500u16));
        let rows = match result {
            Ok((value, closed)) => {
                if closed {
                    worker.discard();
                }
                value?
            }
            Err(status) => {
                worker.discard();
                return Err(status);
            }
        };
        drop(worker);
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

impl Worker {
    fn open(
        config: postgres::Config,
        name: String,
        schema: Json,
        capacity: tokio::sync::SemaphorePermit<'static>,
        mode: Startup,
        relation: Option<Arc<query::Table>>,
    ) -> Result<Self, String> {
        let (sender, rx) = sync_channel::<Job>(1);
        let (startup, ready) = sync_channel(1);

        let worker = std::thread::Builder::new()
            .name("swift-postgres".into())
            .spawn(move || {
                let _capacity = capacity;
                let mut db =
                    match connect(config.clone(), &name, &schema, &mode, relation.as_deref()) {
                        Ok(db) => db,
                        Err(e) => {
                            let _ = startup.send(Err(e));
                            return;
                        }
                    };
                drop(mode);
                let _ = startup.send(Ok(()));
                while let Ok((q, reply)) = rx.recv() {
                    // Check the connection before submitting the operation. A
                    // failed write may already have committed and must never
                    // be replayed on a replacement connection.
                    if db.is_closed() || db.simple_query("SELECT 1").is_err() {
                        match connect(
                            config.clone(),
                            &name,
                            &schema,
                            &Startup::Check,
                            relation.as_deref(),
                        ) {
                            Ok(replacement) => db = replacement,
                            Err(_) => {
                                let _ = reply.send((Err(503), true));
                                break;
                            }
                        }
                    }
                    let result = run(&mut db, &name, q, relation.as_deref());
                    let closed = db.is_closed();
                    let _ = reply.send((result, closed));
                    if closed {
                        break;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        let worker = Self {
            sender: Some(sender),
            worker: Some(worker),
        };
        ready.recv().map_err(|_| "database worker exited")??;
        Ok(worker)
    }
}

fn definition(
    tx: &mut postgres::Transaction<'_>,
    name: &str,
    table: &query::Table,
    previous: Option<&query::Table>,
) -> Result<Vec<String>, String> {
    let error = |_: postgres::Error| "PostgreSQL table initialization failed".to_owned();
    let mut definitions = Vec::new();
    for (field, shape) in table.schema["properties"]
        .as_object()
        .ok_or("missing properties")?
    {
        if previous.is_some_and(|old| old.schema["properties"].get(field).is_some()) {
            continue;
        }
        let nullable = shape["anyOf"].is_array();
        let rule = if nullable { &shape["anyOf"][0] } else { shape };
        let ty = match rule["type"].as_str() {
            Some("integer") => "BIGINT",
            Some("string") => "TEXT",
            Some("number") => "DOUBLE PRECISION",
            Some("boolean") => "BOOLEAN",
            _ => return Err("unsupported PostgreSQL column".into()),
        };
        let mut def = format!("\"{field}\" {ty}");
        if !nullable {
            def.push_str(" NOT NULL");
        }
        if let Some(target) = table.references.get(field) {
            if target != name
                && tx
                    .query_opt("SELECT name FROM swift_relations WHERE name=$1", &[target])
                    .map_err(error)?
                    .is_none()
            {
                return Err("open the referenced PostgreSQL table first".into());
            }
            def.push_str(&format!(
                " REFERENCES hydro_{target}(id) ON DELETE RESTRICT"
            ));
        }
        definitions.push(def);
    }
    Ok(definitions)
}

fn metadata(table: &query::Table) -> Json {
    serde_json::json!({"model":table.schema,"references":table.references})
}

fn initialize_table(
    tx: &mut postgres::Transaction<'_>,
    name: &str,
    table: &query::Table,
    startup: &Startup,
) -> Result<(), String> {
    let error = |_: postgres::Error| "PostgreSQL table initialization failed".to_owned();
    let target = metadata(table);
    if !matches!(startup, Startup::Check) {
        tx.query_one(
            "SELECT pg_advisory_xact_lock(hashtext('swift_relations')::bigint)",
            &[],
        )
        .map_err(error)?;
        tx.batch_execute("CREATE TABLE IF NOT EXISTS swift_relations(name TEXT PRIMARY KEY,model JSONB NOT NULL);
            CREATE TABLE IF NOT EXISTS swift_relation_history(name TEXT NOT NULL REFERENCES swift_relations(name),
            version BIGINT NOT NULL CHECK(version>0),model JSONB NOT NULL,PRIMARY KEY(name,version))").map_err(error)?;
    }
    let current = tx
        .query_opt("SELECT model FROM swift_relations WHERE name=$1", &[&name])
        .map_err(error)?;
    let Some(current) = current else {
        if !matches!(startup, Startup::Open) {
            return Err("missing previous PostgreSQL table schema".into());
        }
        let mut columns = definition(tx, name, table, None)?;
        columns.insert(0, "id BIGSERIAL PRIMARY KEY".to_owned());
        tx.batch_execute(&format!(
            "CREATE TABLE {} ({})",
            table.name,
            columns.join(",")
        ))
        .map_err(error)?;
        tx.execute(
            "INSERT INTO swift_relations(name,model) VALUES($1,$2)",
            &[&name, &target],
        )
        .map_err(error)?;
        record_version(tx, name, 1, &target)?;
        return check_table(tx, table);
    };
    let saved: Json = current.get(0);
    let latest = tx.query_opt("SELECT version,model FROM swift_relation_history WHERE name=$1 ORDER BY version DESC LIMIT 1", &[&name]).map_err(error)?;
    let version = if let Some(row) = latest {
        if row.get::<_, Json>(1) != saved {
            return Err("PostgreSQL migration history mismatch".into());
        }
        let version = row.get::<_, i64>(0);
        let count = tx
            .query_one(
                "SELECT count(*) FROM swift_relation_history WHERE name=$1",
                &[&name],
            )
            .map_err(error)?
            .get::<_, i64>(0);
        if version != count {
            return Err("PostgreSQL migration history gap".into());
        }
        version
    } else {
        if matches!(startup, Startup::Check) {
            return Err("missing PostgreSQL migration history".into());
        }
        record_version(tx, name, 1, &saved)?;
        1
    };
    if let Startup::Upgrade(migration) = startup {
        let old = migration
            .old
            .sql
            .table
            .as_ref()
            .ok_or("missing previous table")?;
        let prior = metadata(old);
        if saved == target {
            let replay = tx.query_opt("SELECT 1 FROM swift_relation_history WHERE name=$1 AND version=$2 AND model=$3",
                &[&name, &(migration.version-1), &prior]).map_err(error)?;
            if version != migration.version || replay.is_none() {
                return Err("PostgreSQL migration history mismatch".into());
            }
        } else {
            if version != migration.version - 1 || saved != prior {
                return Err(
                    "PostgreSQL migration requires the preceding version and matching schema"
                        .into(),
                );
            }
            check_table(tx, old)?;
            for column in definition(tx, name, table, Some(old))? {
                tx.batch_execute(&format!("ALTER TABLE {} ADD COLUMN {column}", table.name))
                    .map_err(error)?;
            }
            migrate_rows(tx, table, migration)?;
            tx.execute(
                "UPDATE swift_relations SET model=$2 WHERE name=$1",
                &[&name, &target],
            )
            .map_err(error)?;
            record_version(tx, name, migration.version, &target)?;
        }
    } else if saved != target {
        return Err("PostgreSQL table schema mismatch".into());
    }
    check_table(tx, table)
}

fn record_version(
    tx: &mut postgres::Transaction<'_>,
    name: &str,
    version: i64,
    model: &Json,
) -> Result<(), String> {
    tx.execute(
        "INSERT INTO swift_relation_history(name,version,model) VALUES($1,$2,$3)",
        &[&name, &version, model],
    )
    .map_err(|_| "PostgreSQL migration history failed")?;
    Ok(())
}

fn migrate_rows(
    tx: &mut postgres::Transaction<'_>,
    table: &query::Table,
    migration: &Migration,
) -> Result<(), String> {
    let error = |_: postgres::Error| "PostgreSQL migration failed".to_owned();
    let name = &table.name;
    let fields = table.schema["properties"]
        .as_object()
        .ok_or("missing properties")?;
    let old = migration
        .old
        .sql
        .table
        .as_ref()
        .ok_or("missing previous table")?;
    let prior = &old.schema["properties"];
    let added = fields
        .keys()
        .filter(|key| prior.get(*key).is_none())
        .map(|key| format!("\"{key}\""))
        .collect::<Vec<_>>()
        .join(",");
    let read = tx
        .prepare(&format!(
            "SELECT id,to_jsonb(t)-'id' FROM {name} t WHERE id>$1 ORDER BY id LIMIT 1"
        ))
        .map_err(error)?;
    let write = tx.prepare(&format!("UPDATE {name} SET ({added})=(SELECT {added} FROM jsonb_populate_record(NULL::{name},$1)) WHERE id=$2")).map_err(error)?;
    let mut cursor = 0i64;
    while let Some(row) = tx.query_opt(&read, &[&cursor]).map_err(error)? {
        cursor = row.get(0);
        let mut before: Json = row.get(1);
        before
            .as_object_mut()
            .ok_or("invalid stored row")?
            .retain(|key, _| prior.get(key).is_some());
        let after = table::upgrade_row(
            &migration.old.prototype,
            &migration.target,
            migration.upgrade,
            &before,
        )?;
        if tx.execute(&write, &[&after, &cursor]).map_err(error)? != 1 {
            return Err("PostgreSQL migration lost a row".into());
        }
    }
    Ok(())
}

fn check_table(tx: &mut postgres::Transaction<'_>, table: &query::Table) -> Result<(), String> {
    let error = |_: postgres::Error| "PostgreSQL table initialization failed".to_owned();
    let drift = tx.query_one("SELECT EXISTS(SELECT 1 FROM pg_index WHERE indrelid=to_regclass($1) AND NOT indisprimary)
        OR EXISTS(SELECT 1 FROM pg_trigger WHERE tgrelid=to_regclass($1) AND NOT tgisinternal)
        OR EXISTS(SELECT 1 FROM pg_constraint WHERE conrelid=to_regclass($1) AND contype NOT IN ('p','f','n'))",
        &[&table.name]).map_err(error)?;
    if drift.get::<_, bool>(0) {
        return Err("PostgreSQL table constraint or index drift".into());
    }
    let keys = tx
        .query(
            "SELECT c.contype::text,a.attname,p.relname,b.attname,c.confdeltype::text
        FROM pg_constraint c
        JOIN pg_attribute a ON a.attrelid=c.conrelid AND a.attnum=c.conkey[1]
        LEFT JOIN pg_class p ON p.oid=c.confrelid
        LEFT JOIN pg_attribute b ON b.attrelid=c.confrelid AND b.attnum=c.confkey[1]
        WHERE c.conrelid=to_regclass($1) AND c.contype IN ('p','f')
        AND cardinality(c.conkey)=1 AND c.convalidated AND NOT c.condeferrable
        AND (c.contype='p' OR (c.confupdtype='a' AND c.confmatchtype='s'
            AND p.relnamespace=(SELECT relnamespace FROM pg_class WHERE oid=c.conrelid)))",
            &[&table.name],
        )
        .map_err(error)?;
    if keys.len() != table.references.len() + 1 {
        return Err("PostgreSQL key drift".into());
    }
    let mut checked = HashSet::new();
    for key in keys {
        let kind = key.get::<_, String>(0);
        let field = key.get::<_, String>(1);
        if !checked.insert(field.clone()) {
            return Err("PostgreSQL key drift".into());
        }
        if field == "id" && kind == "p" {
            continue;
        }
        let target = table
            .references
            .get(&field)
            .ok_or("unexpected PostgreSQL reference")?;
        if kind != "f"
            || key.get::<_, Option<String>>(2).as_deref() != Some(&format!("hydro_{target}"))
            || key.get::<_, Option<String>>(3).as_deref() != Some("id")
            || key.get::<_, String>(4) != "r"
        {
            return Err("PostgreSQL reference drift".into());
        }
    }
    let columns=tx.query("SELECT column_name,data_type,is_nullable,column_default,is_generated FROM information_schema.columns WHERE table_schema=current_schema() AND table_name=$1",&[&table.name]).map_err(error)?;
    let properties = table.schema["properties"]
        .as_object()
        .ok_or("missing properties")?;
    if columns.len() != properties.len() + 1 {
        return Err("PostgreSQL table column drift".into());
    }
    for col in columns {
        let key = col.get::<_, String>(0);
        let ty = col.get::<_, String>(1);
        let nullable = col.get::<_, String>(2) == "YES";
        let default = col.get::<_, Option<String>>(3);
        if key == "id" && ty == "bigint" && !nullable {
            if default
                .as_deref()
                .is_none_or(|s| !s.starts_with("nextval("))
            {
                return Err("PostgreSQL ID sequence drift".into());
            }
            continue;
        }
        if default.is_some() || col.get::<_, String>(4) != "NEVER" {
            return Err("PostgreSQL table column drift".into());
        }
        let prop = properties
            .get(&key)
            .ok_or("unexpected PostgreSQL table field")?;
        let optional = prop["anyOf"].is_array();
        let rule = if optional { &prop["anyOf"][0] } else { prop };
        let expected = match rule["type"].as_str() {
            Some("integer") => "bigint",
            Some("string") => "text",
            Some("number") => "double precision",
            Some("boolean") => "boolean",
            _ => return Err("unsupported PostgreSQL column".into()),
        };
        if ty != expected || nullable != optional {
            return Err("PostgreSQL table column drift".into());
        }
    }
    Ok(())
}

fn run_table(db: &mut Client, table: &query::Table, q: Query) -> Result<Rows, u16> {
    let name = &table.name;
    let err = |e: postgres::Error| {
        if e.code().is_some_and(|code| code.code().starts_with("23")) {
            409u16
        } else {
            500u16
        }
    };
    let columns = table.schema["properties"]
        .as_object()
        .ok_or(500u16)?
        .keys()
        .map(|key| format!("\"{key}\""))
        .collect::<Vec<_>>()
        .join(",");
    let projection = "t.id,to_jsonb(t)-'id'";
    let rows=match q {
        Query::Relational(query)=>return query::pg::relational(db,table,&query)?.run(db,"").map(Rows::Projection),
        Query::Select(_)=>return Err(422),
        Query::Add(values)=>{
            let mut tx=db.transaction().map_err(err)?;
            let statement=tx.prepare(&format!("INSERT INTO {name} AS t ({columns}) SELECT {columns} FROM jsonb_populate_record(NULL::{name},$1) RETURNING {projection}")).map_err(err)?;
            let mut rows=Vec::new();
            for value in values { rows.push(tx.query_one(&statement,&[&value]).map_err(err)?); }
            tx.commit().map_err(err)?;
            rows
        }
        Query::Get(id)=>db.query(&format!("SELECT {projection} FROM {name} AS t WHERE t.id=$1"),&[&id]).map_err(err)?,
        Query::Page(cursor,limit)=>db.query(&format!("SELECT {projection} FROM {name} AS t WHERE t.id>$1 ORDER BY t.id LIMIT $2"),&[&cursor,&limit]).map_err(err)?,
        Query::Replace(id,value)=>db.query(&format!("UPDATE {name} AS t SET ({columns})=(SELECT {columns} FROM jsonb_populate_record(NULL::{name},$2)) WHERE t.id=$1 RETURNING {projection}"),&[&id,&value]).map_err(err)?,
        Query::Delete(id)=>{
            if db.execute(&format!("DELETE FROM {name} WHERE id=$1"),&[&id]).map_err(err)?==0 {return Err(404);}
            Vec::new()
        }
    };
    rows.iter()
        .map(|row| Ok((row.try_get(0).map_err(err)?, row.try_get(1).map_err(err)?)))
        .collect::<Result<Vec<_>, _>>()
        .map(Rows::Documents)
}
