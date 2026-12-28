//! A lazy producer gets one zero-based index per poll, using the same capacity as
//! request handlers. The network executor never calls native code directly.
use super::*;
use axum::http::{HeaderName, HeaderValue, header};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::io;

#[derive(Clone)]
struct Producer(Callback);

pub(super) fn response(content: &Value, next: &Value) -> Option<Response> {
    let Data::Callback(callback) = next.data else {
        return None;
    };
    let mime = HeaderValue::from_str(as_text(content).ok()?).ok()?;
    let mut response = StatusCode::OK.into_response();
    response.headers_mut().insert(header::CONTENT_TYPE, mime);
    response.extensions_mut().insert(Producer(callback));
    Some(response)
}

pub(super) fn headers(mut res: Response, values: &Value) -> Option<Response> {
    let Data::List(items) = &values.data else {
        return None;
    };
    for item in items {
        let Data::Record(kind, f) = &item.data else {
            return None;
        };
        if kind != "!swift:Header" {
            return None;
        }
        let name = HeaderName::from_bytes(as_text(&f[0].1).ok()?.as_bytes()).ok()?;
        if matches!(
            name.as_str(),
            "connection"
                | "content-length"
                | "transfer-encoding"
                | "keep-alive"
                | "upgrade"
                | "trailer"
                | "te"
                | "proxy-connection"
        ) {
            return None;
        }
        let value = HeaderValue::from_str(as_text(&f[1].1).ok()?).ok()?;
        if name == header::SET_COOKIE {
            res.headers_mut().append(name, value);
        } else {
            res.headers_mut().insert(name, value);
        }
    }
    Some(res)
}

// The guard travels with the stream, including while a blocking producer
// runs. Retain admission until the disconnect callback runs or the runtime stops.
struct Guard {
    slot: Option<tokio::sync::OwnedSemaphorePermit>,
    notify: Option<Callback>,
    scheduler: scheduler::Scheduler,
    cache: lifecycle::Cache,
}
impl Drop for Guard {
    fn drop(&mut self) {
        let slot = self.slot.take();
        let mut cache = std::mem::take(&mut self.cache);
        let cleanup = self.scheduler.cleanup.clone();
        let notify = self.notify.take();
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            rt.spawn(async move {
                let _slot = slot;
                if let Some(cb) = notify {
                    let _ = cleanup.invoke(cb, string("cancelled")).await;
                }
                cache.clear(&cleanup).await;
            });
        }
    }
}
pub(super) async fn attach(
    mut res: Response,
    scheduler: scheduler::Scheduler,
    slot: tokio::sync::OwnedSemaphorePermit,
    notify: Option<Callback>,
    mut cache: lifecycle::Cache,
) -> Response {
    let Some(Producer(next)) = res.extensions_mut().remove::<Producer>() else {
        cache.clear(&scheduler.cleanup).await;
        return res;
    };
    let guard = Guard {
        slot: Some(slot),
        notify,
        scheduler,
        cache,
    };
    let chunks = futures_util::stream::try_unfold((0u64, guard), move |(i, guard)| async move {
        let index = make(Data::Number(BigRational::from_integer(i.into())), 0);
        // The job owns the guard until the native poll returns. Dropping
        // the body signals the job without releasing its services early.
        let (_sender, rx) = tokio::sync::watch::channel(false);
        let exec = scheduler::Execution::request(&guard.scheduler, rx);
        let job = tokio::spawn(async move {
            let data = exec.invoke(next, index).await;
            (guard, data)
        });
        let (mut guard, data) = job.await.map_err(io::Error::other)?;
        let data = data.map_err(io::Error::other)?;
        match &data.data {
            Data::Nothing => {
                if let Some(cb) = guard.notify.take() {
                    let _ = guard.scheduler.cleanup.invoke(cb, string("complete")).await;
                }
                Ok(None)
            }
            Data::Text(s) if !s.is_empty() && s.len() <= MAX_BYTES => Ok(Some((
                axum::body::Bytes::copy_from_slice(s.as_bytes()),
                (i + 1, guard),
            ))),
            Data::Record(kind, fields) if kind == "!swift:BinaryChunk" => {
                let Data::Text(encoded) = &fields[0].1.data else {
                    return Err(io::Error::other("expected base64 text"));
                };
                if encoded.len() > (MAX_BYTES / 3 + 1) * 4 {
                    return Err(io::Error::other("binary chunk exceeds limit"));
                }
                let bytes = STANDARD
                    .decode(encoded)
                    .map_err(|_| io::Error::other("invalid base64 chunk"))?;
                if bytes.is_empty() || bytes.len() > MAX_BYTES {
                    return Err(io::Error::other(
                        "expected nonempty binary chunk within limit",
                    ));
                }
                Ok(Some((axum::body::Bytes::from(bytes), (i + 1, guard))))
            }
            _ => {
                if let Some(cb) = guard.notify.take() {
                    let _ = guard.scheduler.cleanup.invoke(cb, string("error")).await;
                }
                Err(io::Error::other("expected nonempty text chunk or nothing"))
            }
        }
    });
    *res.body_mut() = axum::body::Body::from_stream(chunks);
    res
}
