//! Versioned synchronous stream ABI. One bounded channel slot joins the async
//! body pump to a blocking Hydrogen callback. Values own opaque handles, never a
//! Rust HTTP body layout. Dropping the handle aborts its producer.
use super::*;
use axum::body::{Body, Bytes};
use futures_util::StreamExt;
use std::{error::Error, io, sync::Mutex, time::Duration};
use tokio::sync::{mpsc, watch};

pub(super) type End = Result<(), &'static str>;

#[derive(Debug)]
pub(crate) struct Incoming {
    receiver: Mutex<Reader>,
    pipe: Pipe,
}

#[derive(Debug)]
pub(super) struct Pipe {
    abort: tokio::task::AbortHandle,
    blocking: Option<Arc<Semaphore>>,
    interrupted: std::sync::atomic::AtomicBool,
    // Separate from the reader lock so cancellation can wake blocking_recv.
    terminal: Arc<Mutex<Option<End>>>,
}

#[derive(Debug)]
struct Reader {
    channel: mpsc::Receiver<Bytes>,
    mode: Option<Mode>,
}

#[derive(Debug)]
enum Mode {
    Binary,
    Text(Vec<u8>),
}

pub(super) struct CancelOnDrop(pub Arc<Value>);

impl CancelOnDrop {
    pub fn deadline(&self) {
        self.interrupt("request processing deadline exceeded");
    }

    fn interrupt(&self, reason: &'static str) {
        match &self.0.data {
            Data::Incoming(stream) => stream.pipe.interrupt(reason),
            Data::Multipart(stream) => stream.interrupt(reason),
            _ => {}
        }
    }
}

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.interrupt("stream cancelled");
    }
}

impl Pipe {
    pub fn interrupt(&self, reason: &'static str) {
        let mut terminal = self.terminal.lock().unwrap();
        self.interrupted.store(true, Ordering::Release);
        terminal.get_or_insert(Err(reason));
        self.abort.abort();
    }
}

impl Incoming {
    fn read(&self) -> Result<Option<Bytes>, &'static str> {
        let mut receiver = self.receiver.lock().map_err(|_| "stream unavailable")?;
        if !matches!(receiver.mode.get_or_insert(Mode::Binary), Mode::Binary) {
            return Err("cannot mix text and binary stream reads");
        }
        self.pipe.recv(&mut receiver.channel)
    }

    fn read_text(&self) -> Result<Option<String>, &'static str> {
        let mut reader = self.receiver.lock().map_err(|_| "stream unavailable")?;
        let Reader { channel, mode } = &mut *reader;
        let Mode::Text(pending) = mode.get_or_insert_with(|| Mode::Text(Vec::new())) else {
            return Err("cannot mix text and binary stream reads");
        };
        loop {
            let Some(bytes) = self.pipe.recv(channel)? else {
                return if pending.is_empty() {
                    Ok(None)
                } else {
                    self.invalid_text()
                };
            };
            pending.extend_from_slice(&bytes);
            let valid = match std::str::from_utf8(pending) {
                Ok(text) => text.len(),
                Err(err) if err.error_len().is_none() => err.valid_up_to(),
                Err(_) => return self.invalid_text(),
            };
            if valid > 0 {
                let suffix = pending.split_off(valid);
                let text = String::from_utf8(std::mem::replace(pending, suffix))
                    .map_err(|_| "invalid UTF-8")?;
                return Ok(Some(text));
            }
        }
    }

    fn invalid_text(&self) -> Result<Option<String>, &'static str> {
        let mut terminal = self
            .pipe
            .terminal
            .lock()
            .map_err(|_| "stream unavailable")?;
        self.pipe.interrupted.store(true, Ordering::Release);
        if let Some(Err(reason)) = *terminal {
            return Err(reason);
        }
        *terminal = Some(Err("invalid UTF-8"));
        self.pipe.abort.abort();
        Err("invalid UTF-8")
    }
}

impl Pipe {
    pub fn check_error(&self) -> End {
        self.terminal
            .lock()
            .map_err(|_| "stream unavailable")?
            .unwrap_or(Ok(()))
    }

    pub fn recv<T>(&self, channel: &mut mpsc::Receiver<T>) -> Result<Option<T>, &'static str> {
        // A buffered item or EOF needs no blocking permit. Otherwise a
        // synchronous helper inside an async handler could occupy the
        // last worker while waiting for network input.
        let _permit = if let Some(limit) = &self.blocking {
            match channel.try_recv() {
                Ok(item) => return self.finish_read(Some(item)),
                Err(mpsc::error::TryRecvError::Disconnected) => return self.finish_read(None),
                Err(mpsc::error::TryRecvError::Empty) => {}
            }
            match limit.try_acquire() {
                Ok(permit) => Some(permit),
                Err(_) => {
                    self.interrupt("blocking stream capacity reached");
                    return Err("blocking stream capacity reached");
                }
            }
        } else {
            None
        };
        self.finish_read(channel.blocking_recv())
    }

    pub fn finish_read<T>(&self, next: Option<T>) -> Result<Option<T>, &'static str> {
        let mut terminal = self.terminal.lock().map_err(|_| "stream unavailable")?;
        match *terminal {
            // A producer can report a later frame error before the reader
            // checks the terminal state. Preserve delivery order unless the
            // consumer explicitly interrupted the stream.
            Some(Err(_)) if next.is_some() && !self.interrupted.load(Ordering::Acquire) => Ok(next),
            Some(Err(reason)) => Err(reason),
            Some(Ok(())) => Ok(next),
            None if next.is_some() => Ok(next),
            None => {
                *terminal = Some(Err("request stream interrupted"));
                Err("request stream interrupted")
            }
        }
    }
}
impl PartialEq for Incoming {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}
impl Drop for Pipe {
    fn drop(&mut self) {
        self.abort.abort();
    }
}

pub(super) fn limits(v: &Value) -> Result<(usize, usize), String> {
    let Data::Record(n, fields) = &v.data else {
        return Err("expected IncomingStream".into());
    };
    if !matches!(
        n.as_str(),
        "!swift:IncomingStream" | "!swift:MultipartStream"
    ) {
        return Err("expected IncomingStream".into());
    }
    let integer = |v: &Value| match &v.data {
        Data::Number(n) if n.is_integer() => n.to_integer().to_usize(),
        _ => None,
    };
    let chunk = integer(&fields[0].1).ok_or("chunkBytes must be an integer")?;
    let total = integer(&fields[1].1).ok_or("totalBytes must be an integer")?;
    if !(1..=16_384).contains(&chunk) || !(1..=1_073_741_824).contains(&total) || chunk > total {
        return Err("IncomingStream needs chunkBytes 1..16384 and totalBytes up to 1 GiB".into());
    }
    Ok((chunk, total))
}

pub(super) fn multipart_limits(v: &Value) -> Result<(usize, usize, usize), String> {
    let (chunk, total) = limits(v)?;
    let Data::Record(_, fields) = &v.data else {
        return Err("expected MultipartStream".into());
    };
    let Some(Data::Number(part)) = fields.get(2).map(|(_, v)| &v.data) else {
        return Err("expected partBytes".into());
    };
    let part = part
        .is_integer()
        .then(|| part.to_integer().to_usize())
        .flatten()
        .filter(|n| (1..=MAX_BYTES.min(total)).contains(n))
        .ok_or("partBytes must be within 1..16 MiB and the total byte limit")?;
    Ok((chunk, total, part))
}

pub(super) fn classify(error: &axum::Error) -> &'static str {
    let mut cause: &(dyn Error + 'static) = error;
    loop {
        if cause.is::<http_body_util::LengthLimitError>() {
            return "request stream size limit exceeded";
        }
        if let Some(io) = cause.downcast_ref::<io::Error>() {
            return match io.kind() {
                io::ErrorKind::UnexpectedEof
                | io::ErrorKind::ConnectionReset
                | io::ErrorKind::ConnectionAborted
                | io::ErrorKind::BrokenPipe => "client disconnected",
                io::ErrorKind::InvalidInput | io::ErrorKind::InvalidData => {
                    "malformed request framing"
                }
                _ => "request transport failure",
            };
        }
        let Some(next) = cause.source() else {
            return "request transport failure";
        };
        cause = next;
    }
}

async fn pump(body: Body, chunk: usize, total: usize, send: &mpsc::Sender<Bytes>) -> End {
    let mut input = body.into_data_stream();
    let mut count = 0usize;
    loop {
        // Reserve before polling the next frame. A full queue must stop reads
        // and must not consume the network inactivity budget.
        let mut permit = send.reserve().await.map_err(|_| "stream cancelled")?;
        let frame = tokio::time::timeout(Duration::from_secs(15), input.next())
            .await
            .map_err(|_| "request stream timed out")?;
        let Some(frame) = frame else { return Ok(()) };
        let mut bytes = frame.map_err(|e| classify(&e))?;
        count = count
            .checked_add(bytes.len())
            .filter(|n| *n <= total)
            .ok_or("request stream size limit exceeded")?;
        if bytes.is_empty() {
            continue;
        }
        loop {
            permit.send(bytes.split_to(chunk.min(bytes.len())));
            if bytes.is_empty() {
                break;
            }
            permit = send.reserve().await.map_err(|_| "stream cancelled")?;
        }
    }
}

pub(super) fn create(
    body: Body,
    chunk: usize,
    total: usize,
    stop: watch::Receiver<bool>,
    blocking: Option<Arc<Semaphore>>,
) -> Arc<Value> {
    let (pipe, receiver) = Pipe::start(stop, blocking, move |send| async move {
        pump(body, chunk, total, &send).await
    });
    make(
        Data::Incoming(Incoming {
            receiver: Mutex::new(Reader {
                channel: receiver,
                mode: None,
            }),
            pipe,
        }),
        0,
    )
}

impl Pipe {
    pub fn start<T: Send + 'static, F: Future<Output = End> + Send + 'static>(
        mut stop: watch::Receiver<bool>,
        blocking: Option<Arc<Semaphore>>,
        pump: impl FnOnce(mpsc::Sender<T>) -> F,
    ) -> (Self, mpsc::Receiver<T>) {
        let (send, receiver) = mpsc::channel(1);
        let future = pump(send.clone());
        let terminal = Arc::new(Mutex::new(None));
        let result = terminal.clone();
        let task = tokio::spawn(async move {
            let end = tokio::select! {
                biased;
                _ = stop.wait_for(|stopping| *stopping) => Err("request stream shutting down"),
                result = tokio::time::timeout(Duration::from_secs(60), future) =>
                    result.unwrap_or(Err("request stream deadline exceeded")),
            };
            result.lock().unwrap().get_or_insert(end);
            drop(send);
        });
        (
            Self {
                abort: task.abort_handle(),
                blocking,
                interrupted: std::sync::atomic::AtomicBool::new(false),
                terminal,
            },
            receiver,
        )
    }
}

fn binary_result(result: Result<Option<Bytes>, &'static str>) -> *const Value {
    match result {
        Ok(Some(bytes)) => success(make(Data::Bytes(bytes.to_vec()), 0)),
        Ok(None) => success(make(Data::Nothing, 0)),
        Err(reason) => failure(reason),
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hydrogen_swift_read_async_v1(input: *const Value) -> *mut future::Frame {
    let frame = future::hydrogen_future_new_v1(poll_read, future::hydrogen_future_free_v1, 1);
    unsafe { future::hydrogen_future_set_v1(frame, 0, hydrogen_retain(input)) };
    frame
}

unsafe extern "C" fn poll_read(
    frame: *mut future::Frame,
    cx: *mut std::task::Context<'_>,
    out: *mut *const Value,
) -> i32 {
    let input = value(unsafe { future::hydrogen_future_borrow_v1(frame, 0) });
    let result = match &input.data {
        Data::Incoming(stream) => match stream.receiver.try_lock() {
            Ok(mut reader) if !matches!(reader.mode, Some(Mode::Text(_))) => {
                reader.mode = Some(Mode::Binary);
                match reader.channel.poll_recv(unsafe { &mut *cx }) {
                    std::task::Poll::Pending => return 0,
                    std::task::Poll::Ready(next) => stream.pipe.finish_read(next),
                }
            }
            Ok(_) => Err("cannot mix text and binary stream reads"),
            Err(_) => Err("stream already in use"),
        },
        _ => Err("expected request stream"),
    };
    unsafe { *out = binary_result(result) };
    1
}

fn success(v: Arc<Value>) -> *const Value {
    Arc::into_raw(make(Data::Outcome(true, v), 0))
}
fn failure(message: &str) -> *const Value {
    let error = make(Data::Error("STREAM".into(), message.into()), 0);
    Arc::into_raw(make(Data::Outcome(false, error), 0))
}

// Inputs are borrowed runtime values. The returned Value is owned by the
// compiled caller and released by normal Hydrogen IR drops. No panic crosses C.
#[unsafe(no_mangle)]
unsafe extern "C" fn hydrogen_swift_input_v1(
    op: u32,
    a: *const Value,
    b: *const Value,
    _line: u32,
) -> *const Value {
    match op {
        0 => {
            let result = match &value(a).data {
                Data::Incoming(stream) => stream.read(),
                Data::Multipart(handle) => handle.read(),
                _ => return failure("expected request stream"),
            };
            binary_result(result)
        }
        1 => match &value(a).data {
            Data::Bytes(bytes) => success(make(
                Data::Number(BigRational::from_integer(bytes.len().into())),
                0,
            )),
            _ => failure("expected bytes"),
        },
        2 => match (&value(a).data, &value(b).data) {
            (Data::Bytes(bytes), Data::Number(n)) if n.is_integer() => {
                match n.to_integer().to_usize().and_then(|i| bytes.get(i)) {
                    Some(byte) => success(make(
                        Data::Number(BigRational::from_integer((*byte).into())),
                        0,
                    )),
                    None => failure("byte index out of range"),
                }
            }
            _ => failure("expected bytes and integer index"),
        },
        3 => {
            match &value(a).data {
                Data::Incoming(stream) => stream.pipe.interrupt("stream cancelled"),
                Data::Multipart(handle) => handle.interrupt("stream cancelled"),
                _ => return failure("expected request stream"),
            }
            success(make(Data::Nothing, 0))
        }
        _ => failure("unknown request stream operation"),
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hydrogen_swift_input_v2(
    op: u32,
    a: *const Value,
    _b: *const Value,
    _line: u32,
) -> *const Value {
    match (op, &value(a).data) {
        (4, Data::Bytes(bytes)) if bytes.len() <= MAX_BYTES => match std::str::from_utf8(bytes) {
            Ok(text) => success(string(text)),
            Err(_) => failure("invalid UTF-8"),
        },
        (4, Data::Bytes(_)) => failure("text size limit exceeded"),
        (4, _) => failure("expected bytes"),
        (5, Data::Incoming(stream)) => match stream.read_text() {
            Ok(Some(text)) => success(make(Data::Text(text), 0)),
            Ok(None) => success(make(Data::Nothing, 0)),
            Err(reason) => failure(reason),
        },
        (6, Data::Multipart(handle)) => match handle.next_part() {
            Ok(part) => success(part),
            Err(reason) => failure(reason),
        },
        _ => failure("expected request stream"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn inactivity_and_total_deadlines_have_distinct_causes() {
        let (_stop, closing) = watch::channel(false);
        let stalled =
            Body::from_stream(futures_util::stream::pending::<Result<Bytes, io::Error>>());
        let idle = create(stalled, 1, 16, closing.clone(), None);
        let backed_up = create(Body::from("abc"), 1, 16, closing, None);
        tokio::task::yield_now().await;
        tokio::time::advance(Duration::from_secs(16)).await;
        tokio::task::yield_now().await;
        let Data::Incoming(idle) = &idle.data else {
            unreachable!()
        };
        let Data::Incoming(backed_up) = &backed_up.data else {
            unreachable!()
        };
        assert_eq!(
            *idle.pipe.terminal.lock().unwrap(),
            Some(Err("request stream timed out"))
        );
        assert!(backed_up.pipe.terminal.lock().unwrap().is_none());
        tokio::time::advance(Duration::from_secs(45)).await;
        tokio::task::yield_now().await;
        assert_eq!(
            *backed_up.pipe.terminal.lock().unwrap(),
            Some(Err("request stream deadline exceeded"))
        );
    }

    #[tokio::test]
    async fn cancellation_wakes_blocked_reader_and_retains_terminal_error() {
        let (_send, receive) = mpsc::channel::<Result<Bytes, io::Error>>(1);
        let body = Body::from_stream(futures_util::stream::unfold(receive, |mut rx| async move {
            rx.recv().await.map(|item| (item, rx))
        }));
        let (_stop, closing) = watch::channel(false);
        let value = create(body, 4, 16, closing, None);
        let Data::Incoming(stream) = &value.data else {
            unreachable!()
        };
        let reader = value.clone();
        let task = tokio::task::spawn_blocking(move || {
            let Data::Incoming(stream) = &reader.data else {
                unreachable!()
            };
            stream.read()
        });
        tokio::time::timeout(Duration::from_secs(2), async {
            while stream.receiver.try_lock().is_ok() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        stream.pipe.interrupt("stream cancelled");
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(2), task)
                .await
                .unwrap()
                .unwrap(),
            Err("stream cancelled")
        );
        assert_eq!(
            tokio::task::spawn_blocking(move || {
                let Data::Incoming(stream) = &value.data else {
                    unreachable!()
                };
                stream.read()
            })
            .await
            .unwrap(),
            Err("stream cancelled")
        );
    }

    #[tokio::test]
    async fn eof_between_dequeue_and_terminal_check_keeps_last_chunk() {
        let (_stop, closing) = watch::channel(false);
        let value = create(Body::from("last"), 4, 4, closing, None);
        let Data::Incoming(stream) = &value.data else {
            unreachable!()
        };
        let reader = value.clone();
        let chunk = tokio::task::spawn_blocking(move || {
            let Data::Incoming(stream) = &reader.data else {
                unreachable!()
            };
            stream.receiver.lock().unwrap().channel.blocking_recv()
        })
        .await
        .unwrap();
        tokio::time::timeout(Duration::from_secs(2), async {
            while stream.pipe.terminal.lock().unwrap().is_none() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert_eq!(
            stream.pipe.finish_read(chunk),
            Ok(Some(Bytes::from_static(b"last")))
        );
        assert_eq!(stream.pipe.finish_read::<Bytes>(None), Ok(None));
    }

    #[tokio::test]
    async fn transport_error_after_dequeue_preserves_preceding_bytes() {
        let (_stop, closing) = watch::channel(false);
        let body = Body::from_stream(futures_util::stream::iter([
            Ok(Bytes::from_static(b"a")),
            Err(io::Error::from(io::ErrorKind::InvalidData)),
        ]));
        let value = create(body, 1, 4, closing, None);
        let Data::Incoming(stream) = &value.data else {
            unreachable!()
        };
        let reader = value.clone();
        let chunk = tokio::task::spawn_blocking(move || {
            let Data::Incoming(stream) = &reader.data else {
                unreachable!()
            };
            stream.receiver.lock().unwrap().channel.blocking_recv()
        })
        .await
        .unwrap();
        tokio::time::timeout(Duration::from_secs(2), async {
            while stream.pipe.terminal.lock().unwrap().is_none() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert_eq!(
            stream.pipe.finish_read(chunk),
            Ok(Some(Bytes::from_static(b"a")))
        );
        assert_eq!(
            stream.pipe.finish_read::<Bytes>(None),
            Err("malformed request framing")
        );
    }

    #[tokio::test]
    async fn terminal_states_survive_repeated_reads_and_late_cancel() {
        for (body, expected) in [
            (Body::from("abc"), Ok(None)),
            (
                Body::from("abcd"),
                Err("request stream size limit exceeded"),
            ),
        ] {
            let (_stop, closing) = watch::channel(false);
            let value = create(body, 2, 3, closing, None);
            tokio::task::spawn_blocking(move || {
                let Data::Incoming(stream) = &value.data else {
                    unreachable!()
                };
                if expected.is_ok() {
                    assert_eq!(stream.read().unwrap().unwrap(), "ab");
                    assert_eq!(stream.read().unwrap().unwrap(), "c");
                }
                assert_eq!(stream.read(), expected);
                stream.pipe.interrupt("stream cancelled");
                assert_eq!(stream.read(), expected);
            })
            .await
            .unwrap();
        }
    }
}
