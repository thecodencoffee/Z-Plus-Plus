//! A store keeps its initialized connection and can grow under contention.
//! A lease owns the connection, so a transaction cannot change connections.
use super::*;
use parking_lot::{Condvar, Mutex};
use std::time::{Duration, Instant};

pub(super) const MAX_PER_STORE: usize = 4;
const IDLE: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub(super) struct Pool<T> {
    limit: usize,
    state: Mutex<State<T>>,
    available: Condvar,
}

#[derive(Debug)]
struct State<T> {
    idle: Vec<(Instant, T)>,
    leased: usize,
}

pub(super) struct Lease<'a, T> {
    pool: &'a Pool<T>,
    connection: Option<T>,
}

impl<T> std::ops::Deref for Lease<'_, T> {
    type Target = T;
    fn deref(&self) -> &Self::Target {
        self.connection.as_ref().expect("live lease")
    }
}

impl<T> std::ops::DerefMut for Lease<'_, T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.connection.as_mut().expect("live lease")
    }
}

impl<T> Pool<T> {
    pub fn new(first: T, limit: usize) -> Self {
        Self {
            limit,
            state: Mutex::new(State {
                idle: vec![(Instant::now(), first)],
                leased: 0,
            }),
            available: Condvar::new(),
        }
    }

    pub fn acquire(
        &self,
        timeout: Duration,
        capacity: &'static Semaphore,
        connect: impl FnOnce(tokio::sync::SemaphorePermit<'static>) -> Result<T, u16>,
    ) -> Result<Lease<'_, T>, u16> {
        let deadline = Instant::now() + timeout;
        let mut state = self.state.lock();
        loop {
            while state.idle.len() > 1 && state.idle[0].0.elapsed() >= IDLE {
                state.idle.remove(0);
            }
            if let Some((_, connection)) = state.idle.pop() {
                state.leased += 1;
                drop(state);
                return Ok(Lease {
                    pool: self,
                    connection: Some(connection),
                });
            }
            if self.limit == 1 && state.leased == 0 {
                return Err(500);
            }
            if state.leased < self.limit
                && let Ok(permit) = capacity.try_acquire()
            {
                state.leased += 1;
                drop(state);
                let mut lease = Lease {
                    pool: self,
                    connection: None,
                };
                lease.connection = Some(connect(permit)?);
                return Ok(lease);
            }
            if state.leased == 0 {
                return Err(503);
            }
            if self.available.wait_until(&mut state, deadline).timed_out() {
                return Err(503);
            }
        }
    }
}

impl<T> Lease<'_, T> {
    pub fn discard(&mut self) {
        self.connection.take();
    }
}

impl<T> Drop for Lease<'_, T> {
    fn drop(&mut self) {
        let mut state = self.pool.state.lock();
        state.leased -= 1;
        if let Some(connection) = self.connection.take() {
            state.idle.push((Instant::now(), connection));
        }
        self.pool.available.notify_one();
    }
}

#[derive(Debug)]
pub(super) struct SqlitePool {
    path: String,
    #[cfg(unix)]
    identity: Option<(u64, u64)>,
    foreign_keys: bool,
    connections: Pool<SqliteConnection>,
}

#[cfg(unix)]
fn identity(path: &str) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let info = std::fs::metadata(path).ok()?;
    Some((info.dev(), info.ino()))
}

impl SqlitePool {
    pub fn new(path: &str, db: SqliteConnection, foreign_keys: bool) -> Self {
        // Private memory databases, temporary files and SQLite URI options
        // cannot safely be reopened as ordinary filesystem paths.
        let limit = if path.is_empty() || path == ":memory:" || path.starts_with("file:") {
            1
        } else {
            MAX_PER_STORE
        };
        Self {
            path: path.into(),
            #[cfg(unix)]
            identity: if limit > 1 { identity(path) } else { None },
            foreign_keys,
            connections: Pool::new(db, limit),
        }
    }

    pub fn acquire(&self, timeout: Duration) -> Result<Lease<'_, SqliteConnection>, u16> {
        #[cfg(unix)]
        if self.connections.limit > 1
            && (self.identity.is_none() || identity(&self.path) != self.identity)
        {
            return Err(500);
        }
        let mut lease = self
            .connections
            .acquire(timeout, &CONNECTIONS, |capacity| {
                let db = Connection::open_with_flags(
                    &self.path,
                    rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
                )
                .map_err(|_| 500u16)?;
                db.busy_timeout(Duration::from_secs(5))
                    .map_err(|_| 500u16)?;
                if self.foreign_keys {
                    db.pragma_update(None, "foreign_keys", true)
                        .map_err(|_| 500u16)?;
                }
                Ok(SqliteConnection {
                    db,
                    _capacity: capacity,
                })
            })?;
        if let Err(error) = lease
            .db
            .query_row("PRAGMA schema_version", [], |r| r.get::<_, i64>(0))
        {
            let status = db_error(error);
            if status != 503 {
                lease.discard();
            }
            return Err(status);
        }
        Ok(lease)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_leases_reuse_connections_and_rollback_abandoned_work() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pool.db");
        let path = file.to_str().unwrap();
        let db = connect(path).unwrap();
        db.db
            .execute_batch("CREATE TABLE items(id INTEGER PRIMARY KEY)")
            .unwrap();
        let pool = SqlitePool::new(path, db, true);
        let mut leases = (0..MAX_PER_STORE)
            .map(|_| pool.acquire(Duration::ZERO).unwrap())
            .collect::<Vec<_>>();
        assert!(matches!(pool.acquire(Duration::from_millis(5)), Err(503)));
        let mut writer = leases.pop().unwrap();
        let tx = writer.db.transaction().unwrap();
        tx.execute("INSERT INTO items VALUES(1)", []).unwrap();
        let count = || {
            leases[0]
                .db
                .query_row("SELECT count(*) FROM items", [], |r| r.get::<_, i64>(0))
                .unwrap()
        };
        assert_eq!(count(), 0);
        drop(tx);
        drop(writer);
        let next = pool.acquire(Duration::ZERO).unwrap();
        assert_eq!(next.db.last_insert_rowid(), 1);
        assert_eq!(count(), 0);
        assert_eq!(
            next.db
                .query_row("PRAGMA foreign_keys", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
    }

    #[test]
    fn locked_checkout_reports_busy_and_reuses_connection_after_unlock() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("locked.db");
        let path = file.to_str().unwrap();
        let db = connect(path).unwrap();
        db.db.busy_timeout(Duration::from_millis(5)).unwrap();
        let pool = SqlitePool::new(path, db, false);
        let blocker = connect(path).unwrap();
        blocker.db.execute_batch("BEGIN EXCLUSIVE").unwrap();
        assert!(matches!(pool.acquire(Duration::ZERO), Err(503)));
        blocker.db.execute_batch("ROLLBACK").unwrap();
        assert!(pool.acquire(Duration::ZERO).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_a_replaced_file_even_with_idle_connections() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pool.db");
        let path = file.to_str().unwrap();
        let pool = SqlitePool::new(path, connect(path).unwrap(), false);
        std::fs::rename(&file, dir.path().join("original.db")).unwrap();
        let replacement = connect(path).unwrap();
        assert!(matches!(pool.acquire(Duration::ZERO), Err(500)));
        drop(replacement);
    }

    #[test]
    fn memory_store_waits_for_the_original_connection() {
        let pool = SqlitePool::new(":memory:", connect(":memory:").unwrap(), false);
        let first = pool.acquire(Duration::ZERO).unwrap();
        first
            .db
            .execute_batch("CREATE TABLE items(id INTEGER PRIMARY KEY)")
            .unwrap();
        assert!(matches!(pool.acquire(Duration::ZERO), Err(503)));
        drop(first);
        let next = pool.acquire(Duration::ZERO).unwrap();
        next.db.execute("INSERT INTO items VALUES(7)", []).unwrap();
    }
}
