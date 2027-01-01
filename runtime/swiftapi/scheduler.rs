//! Shared across listeners. Admission spans extraction, queued work, native
//! execution and response streams. A streaming reader cannot take the last
//! execution slot, even if every other reader is waiting on the network.
use super::*;
use std::time::Duration;
use tokio::sync::{OwnedSemaphorePermit, watch};

const WORKERS: usize = 4;

#[derive(Clone)]
pub(super) struct Scheduler {
    admission: Arc<Semaphore>,
    readers: Arc<Semaphore>,
    worker: Arc<Semaphore>,
    pub cleanup: Execution,
    stopping: watch::Sender<bool>,
    pub deadline: Duration,
}

impl Scheduler {
    pub fn new(deadline: Duration) -> Self {
        Self {
            admission: Arc::new(Semaphore::new(32)),
            readers: Arc::new(Semaphore::new(WORKERS - 1)),
            worker: Arc::new(Semaphore::new(WORKERS)),
            cleanup: Execution::cleanup(),
            stopping: watch::channel(false).0,
            deadline,
        }
    }

    pub fn admit(&self) -> Option<OwnedSemaphorePermit> {
        if *self.stopping.borrow() {
            return None;
        }
        self.admission.clone().try_acquire_owned().ok()
    }

    pub fn reader(&self) -> Option<OwnedSemaphorePermit> {
        self.readers.clone().try_acquire_owned().ok()
    }

    // Synchronous stream routes reserve a reader at admission. An async
    // route needs one only if it actually performs a blocking input read.
    pub fn blocking_limit(&self, handler: Callback) -> Option<Arc<Semaphore>> {
        matches!(handler, Callback::Async(_)).then(|| self.readers.clone())
    }

    pub fn shutdown_signal(&self) -> watch::Receiver<bool> {
        self.stopping.subscribe()
    }

    pub async fn drain(&self) {
        let _all = self.admission.acquire_many(32).await;
    }

    pub fn stop(&self) {
        self.readers.close();
        self.stopping.send_replace(true);
        self.worker.close();
    }
}

// Bound idle keep-alive and incomplete-header connections before Axum spawns
// a task for them. Upgraded sockets carry the same permit until dropped.
pub(super) struct Listener(
    pub tokio::net::TcpListener,
    pub Arc<Semaphore>,
    pub watch::Receiver<bool>,
);

pub(super) struct Connection {
    socket: tokio::net::TcpStream,
    closing: Option<Pin<Box<dyn Future<Output = ()> + Send>>>,
    _capacity: OwnedSemaphorePermit,
}

impl axum::serve::Listener for Listener {
    type Io = Connection;
    type Addr = std::net::SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        let capacity = self
            .1
            .clone()
            .acquire_owned()
            .await
            .expect("socket limit stays open");
        let (socket, addr) = axum::serve::Listener::accept(&mut self.0).await;
        let mut force = self.2.clone();
        (
            Connection {
                socket,
                closing: Some(Box::pin(async move {
                    let _ = force.wait_for(|v| *v).await;
                })),
                _capacity: capacity,
            },
            addr,
        )
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        self.0.local_addr()
    }
}

use std::{
    io,
    pin::Pin,
    task::{Context, Poll},
};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

impl Connection {
    fn check_shutdown(&mut self, cx: &mut Context<'_>) -> io::Result<()> {
        if self
            .closing
            .as_mut()
            .is_some_and(|closing| closing.as_mut().poll(cx).is_pending())
        {
            return Ok(());
        }
        self.closing = None;
        Err(io::ErrorKind::ConnectionAborted.into())
    }
}

impl AsyncRead for Connection {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        self.check_shutdown(cx)?;
        Pin::new(&mut self.socket).poll_read(cx, buf)
    }
}

impl AsyncWrite for Connection {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.check_shutdown(cx)?;
        Pin::new(&mut self.socket).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.check_shutdown(cx)?;
        Pin::new(&mut self.socket).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.socket).poll_shutdown(cx)
    }

    fn is_write_vectored(&self) -> bool {
        self.socket.is_write_vectored()
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        self.check_shutdown(cx)?;
        Pin::new(&mut self.socket).poll_write_vectored(cx, bufs)
    }
}

#[derive(Clone)]
pub(super) struct Execution {
    worker: Arc<Semaphore>,
    cancel: Option<watch::Receiver<bool>>,
    shutdown: Option<watch::Receiver<bool>>,
}

struct Wake(tokio::sync::Notify);
impl std::task::Wake for Wake {
    fn wake(self: Arc<Self>) {
        self.0.notify_one();
    }
    fn wake_by_ref(self: &Arc<Self>) {
        self.0.notify_one();
    }
}

impl Execution {
    pub fn cleanup() -> Self {
        Self {
            worker: Arc::new(Semaphore::new(2)),
            cancel: None,
            shutdown: None,
        }
    }
    pub fn request(scheduler: &Scheduler, cancel: watch::Receiver<bool>) -> Self {
        Self {
            worker: scheduler.worker.clone(),
            cancel: Some(cancel),
            shutdown: Some(scheduler.shutdown_signal()),
        }
    }
    async fn cancelled(&self) {
        let (Some(mut cancel), Some(mut stop)) = (self.cancel.clone(), self.shutdown.clone())
        else {
            return std::future::pending().await;
        };
        tokio::select! {
            _=cancel.wait_for(|v| *v)=>{},
            _=stop.wait_for(|v| *v)=>{},
        }
    }
    pub async fn blocking<T: Send + 'static>(
        &self,
        job: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, String> {
        let permit = tokio::select! {
            biased;
            _=self.cancelled()=>return Err("callback cancelled".into()),
            result=self.worker.clone().acquire_owned()=>result.map_err(|_|"scheduler stopped")?,
        };
        // Once running, join before the caller may release its dependencies.
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            job()
        })
        .await
        .map_err(|e| e.to_string())
    }
    pub async fn invoke(&self, cb: Callback, input: Arc<Value>) -> Result<Arc<Value>, String> {
        let Callback::Async(entry) = cb else {
            return self.blocking(move || cb.call(&input)).await;
        };
        let wake = Arc::new(Wake(tokio::sync::Notify::new()));
        let mut task = self
            .blocking(move || unsafe { future::Task::new(entry(Arc::as_ptr(&input))) })
            .await?;
        loop {
            let waker = std::task::Waker::from(wake.clone());
            let next = self
                .blocking(move || {
                    let mut cx = Context::from_waker(&waker);
                    match Pin::new(&mut task).poll(&mut cx) {
                        Poll::Ready(value) => Ok(value),
                        Poll::Pending => Err(task),
                    }
                })
                .await?;
            task = match next {
                Ok(value) => return Ok(value),
                Err(task) => task,
            };
            tokio::select! {
                biased;
                _=self.cancelled()=>return Err("callback cancelled".into()),
                _=wake.0.notified()=>{},
            }
        }
    }
}
