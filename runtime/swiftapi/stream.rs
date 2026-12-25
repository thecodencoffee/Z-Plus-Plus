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
    worker: Arc<Semaphore>,
}
impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(cb) = self.notify.take()
            && let Ok(rt) = tokio::runtime::Handle::try_current()
        {
            let slot = self.slot.take();
            let worker = self.worker.clone();
            rt.spawn(async move {
                if let Ok(permit) = worker.acquire_owned().await {
                    let _ = tokio::task::spawn_blocking(move || {
                        let _guards = (slot, permit);
                        cb.call(&string("cancelled"));
                    })
                    .await;
                }
            });
        }
    }
}
pub(super) fn attach(
    mut res: Response,
    worker: Arc<Semaphore>,
    slot: tokio::sync::OwnedSemaphorePermit,
    notify: Option<Callback>,
) -> Response {
    let Some(Producer(next)) = res.extensions_mut().remove::<Producer>() else {
        return res;
    };
    let guard = Guard {
        slot: Some(slot),
        notify,
        worker,
    };
    let chunks =
        futures_util::stream::try_unfold((0u64, guard), move |(i, mut guard)| async move {
            let permit = guard
                .worker
                .clone()
                .acquire_owned()
                .await
                .map_err(io::Error::other)?;
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                let index = make(Data::Number(BigRational::from_integer(i.into())), 0);
                let data = next.call(&index);
                match &data.data {
                    Data::Nothing => {
                        if let Some(cb) = guard.notify.take() {
                            cb.call(&string("complete"));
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
                            cb.call(&string("error"));
                        }
                        Err(io::Error::other("expected nonempty text chunk or nothing"))
                    }
                }
            })
            .await
            .map_err(io::Error::other)?
        });
    *res.body_mut() = axum::body::Body::from_stream(chunks);
    res
}
