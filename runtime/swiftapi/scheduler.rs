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
    pub worker: Arc<Semaphore>,
    stopping: watch::Sender<bool>,
    pub deadline: Duration,
}

impl Scheduler {
    pub fn new(deadline: Duration) -> Self {
        Self {
            admission: Arc::new(Semaphore::new(32)),
            readers: Arc::new(Semaphore::new(WORKERS - 1)),
            worker: Arc::new(Semaphore::new(WORKERS)),
            stopping: watch::channel(false).0,
            deadline,
        }
    }

    pub fn admit(&self) -> Option<OwnedSemaphorePermit> {
        self.admission.clone().try_acquire_owned().ok()
    }

    pub fn reader(&self) -> Option<OwnedSemaphorePermit> {
        self.readers.clone().try_acquire_owned().ok()
    }

    pub fn shutdown_signal(&self) -> watch::Receiver<bool> {
        self.stopping.subscribe()
    }

    pub fn stop(&self) {
        self.admission.close();
        self.readers.close();
        self.stopping.send_replace(true);
        self.worker.close();
    }
}

// Bound idle keep-alive and incomplete-header connections before Axum spawns
// a task for them. Upgraded sockets carry the same permit until dropped.
pub(super) struct Listener(pub tokio::net::TcpListener, pub Arc<Semaphore>);

pub(super) struct Connection {
    socket: tokio::net::TcpStream,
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
        (
            Connection {
                socket,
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

impl AsyncRead for Connection {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.socket).poll_read(cx, buf)
    }
}

impl AsyncWrite for Connection {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.socket).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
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
        Pin::new(&mut self.socket).poll_write_vectored(cx, bufs)
    }
}
