//! Versioned synchronous stream ABI. One bounded channel slot joins the async
//! body pump to a blocking Z++ callback. Values own opaque handles, never a
//! Rust HTTP body layout. Dropping the handle aborts its producer.
use super::*;
use axum::body::{Body, Bytes};
use futures_util::StreamExt;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;
use tokio::sync::mpsc;

#[derive(Debug)]
pub(crate) struct Incoming {
    receiver: Mutex<mpsc::Receiver<Result<Bytes, String>>>,
    abort: tokio::task::AbortHandle,
    cancelled: AtomicBool,
}
impl PartialEq for Incoming {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}
impl Drop for Incoming {
    fn drop(&mut self) {
        self.abort.abort();
    }
}

pub(super) fn limits(v: &Value) -> Result<(usize, usize), String> {
    let Data::Record(n, fields) = &v.data else {
        return Err("expected IncomingStream".into());
    };
    if n != "!swift:IncomingStream" {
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

pub(super) fn create(body: Body, chunk: usize, total: usize) -> Arc<Value> {
    let (send, receiver) = mpsc::channel(1);
    let task = tokio::spawn(async move {
        let mut input = body.into_data_stream();
        let mut count = 0usize;
        loop {
            let next = tokio::time::timeout(Duration::from_secs(15), input.next()).await;
            let bytes = match next {
                Ok(Some(Ok(bytes))) => bytes,
                Ok(Some(Err(_))) => {
                    let _ = send
                        .send(Err("client disconnected or invalid body".into()))
                        .await;
                    break;
                }
                Ok(None) => break,
                Err(_) => {
                    let _ = send.send(Err("request stream timed out".into())).await;
                    break;
                }
            };
            count = match count.checked_add(bytes.len()) {
                Some(n) if n <= total => n,
                _ => {
                    let _ = send
                        .send(Err("request stream size limit exceeded".into()))
                        .await;
                    break;
                }
            };
            for piece in bytes.chunks(chunk) {
                if send.send(Ok(Bytes::copy_from_slice(piece))).await.is_err() {
                    return;
                }
            }
        }
    });
    make(
        Data::Incoming(Incoming {
            receiver: Mutex::new(receiver),
            abort: task.abort_handle(),
            cancelled: AtomicBool::new(false),
        }),
        0,
    )
}

fn success(v: Arc<Value>) -> *const Value {
    Arc::into_raw(make(Data::Outcome(true, v), 0))
}
fn failure(message: &str) -> *const Value {
    let error = make(Data::Error("STREAM".into(), message.into()), 0);
    Arc::into_raw(make(Data::Outcome(false, error), 0))
}

// Inputs are borrowed runtime values. The returned Value is owned by the
// compiled caller and released by normal Z++ IR drops. No panic crosses C.
#[unsafe(no_mangle)]
unsafe extern "C" fn z_swift_input_v1(
    op: u32,
    a: *const Value,
    b: *const Value,
    _line: u32,
) -> *const Value {
    match op {
        0 => {
            let Data::Incoming(stream) = &value(a).data else {
                return failure("expected request stream");
            };
            if stream.cancelled.load(Ordering::Acquire) {
                return failure("stream cancelled");
            }
            let Ok(mut receiver) = stream.receiver.lock() else {
                return failure("stream unavailable");
            };
            match receiver.blocking_recv() {
                Some(Ok(bytes)) => success(make(Data::Bytes(bytes.to_vec()), 0)),
                Some(Err(reason)) => {
                    stream.cancelled.store(true, Ordering::Release);
                    failure(&reason)
                }
                None => success(make(Data::Nothing, 0)),
            }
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
            let Data::Incoming(stream) = &value(a).data else {
                return failure("expected request stream");
            };
            stream.cancelled.store(true, Ordering::Release);
            stream.abort.abort();
            success(make(Data::Nothing, 0))
        }
        _ => failure("unknown request stream operation"),
    }
}
