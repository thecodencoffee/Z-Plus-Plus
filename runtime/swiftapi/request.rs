//! HTTP extraction, request admission, and bounded native dispatch.
use super::*;
use axum::{
    extract::{FromRequest, Request},
    middleware::Next,
};
use std::{
    sync::atomic::AtomicU64,
    time::{Duration, Instant},
};

#[derive(Clone)]
pub(super) struct Dispatch {
    pub contract: Contract,
    pub pipeline: Arc<std::sync::OnceLock<lifecycle::Pipeline>>,
    pub handler: Handler,
    pub state: Arc<Value>,
    pub integers: Arc<Vec<String>>,
    pub model: Option<Arc<Value>>,
    pub scheduler: scheduler::Scheduler,
}

pub(super) async fn observe(req: Request, next: Next) -> Response {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let start = Instant::now();
    let method = req.method().clone();
    let mut res = next.run(req).await;
    let ms = start.elapsed().as_millis();
    res.headers_mut().insert("x-request-id", id.into());
    res.headers_mut().insert(
        "server-timing",
        format!("app;dur={ms}").parse().expect("numeric duration"),
    );
    if std::env::var_os("ZPP_SWIFT_LOG").is_some() {
        eprintln!(
            "{}",
            serde_json::json!({"id":id,"method":method.as_str(),"status":res.status().as_u16(),"duration_ms":ms})
        );
    }
    res
}

enum Payload {
    Empty,
    Stream(Arc<Value>),
    Json(serde_json::Value),
    Form(HashMap<String, String>),
    File(Arc<Value>),
}
async fn body(
    req: Request,
    prototype: &Value,
    scheduler: &scheduler::Scheduler,
) -> Result<Payload, Response> {
    if let Data::Record(n, f) = &prototype.data {
        if n == "!swift:IncomingStream" {
            let (chunk, total) = input::limits(prototype)
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())?;
            return Ok(Payload::Stream(input::create(
                req.into_body(),
                chunk,
                total,
                scheduler.shutdown_signal(),
            )));
        }
        if n == "!swift:Form" {
            return form_fields(req, prototype).await;
        }
        if n == "!swift:Upload" {
            use base64::{Engine, engine::general_purpose::STANDARD};
            let max = model::upload_limit(&f[0].1)
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())?;
            let mime = req
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            let (name, kind, data) = if mime.starts_with("multipart/form-data") {
                let mut form = axum::extract::Multipart::from_request(req, &())
                    .await
                    .map_err(|e| e.into_response())?;
                let mut file = form
                    .next_field()
                    .await
                    .map_err(|e| e.into_response())?
                    .ok_or_else(|| model::invalid(vec!["body".into()], "expected one file"))?;
                if file.name() != Some("file") {
                    return Err(model::invalid(vec!["body".into()], "expected field file"));
                }
                let name = file
                    .file_name()
                    .ok_or_else(|| model::invalid(vec!["body".into()], "missing filename"))?
                    .to_owned();
                let kind = file
                    .content_type()
                    .unwrap_or("application/octet-stream")
                    .to_owned();
                let mut bytes = Vec::new();
                while let Some(chunk) = file.chunk().await.map_err(|e| e.into_response())? {
                    if bytes.len() + chunk.len() > max {
                        return Err(StatusCode::PAYLOAD_TOO_LARGE.into_response());
                    }
                    bytes.extend_from_slice(&chunk)
                }
                drop(file);
                if form
                    .next_field()
                    .await
                    .map_err(|e| e.into_response())?
                    .is_some()
                {
                    return Err(model::invalid(
                        vec!["body".into()],
                        "expected only one file",
                    ));
                }
                (name, kind, bytes)
            } else if mime == "application/octet-stream" {
                let data = axum::body::to_bytes(req.into_body(), max)
                    .await
                    .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE.into_response())?;
                (String::new(), mime, data.to_vec())
            } else {
                return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response());
            };
            return Ok(Payload::File(make(
                Data::Record(
                    "Upload".into(),
                    vec![
                        ("filename".into(), string(&name)),
                        ("contentType".into(), string(&kind)),
                        (
                            "size".into(),
                            make(
                                Data::Number(BigRational::from_integer(data.len().into())),
                                0,
                            ),
                        ),
                        ("base64".into(), string(&STANDARD.encode(data))),
                    ],
                ),
                0,
            )));
        }
    }
    let parsed = axum::Json::<serde_json::Value>::from_request(req, &()).await;
    let axum::Json(json)=parsed.map_err(|e|(e.status(),axum::Json(serde_json::json!({"detail":[{"location":["body"],"message":"expected JSON within size limit","type":"invalid_json"}]}))).into_response())?;
    Ok(Payload::Json(json))
}

fn record(values: impl Iterator<Item = (String, String)>) -> Arc<Value> {
    make(
        Data::Record(
            "Fields".into(),
            values.map(|(k, v)| (k, string(&v))).collect(),
        ),
        0,
    )
}

impl Dispatch {
    pub async fn handle(
        self,
        params: HashMap<String, String>,
        query: HashMap<String, String>,
        req: Request,
    ) -> Response {
        let Some(admission) = self.scheduler.admit() else {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        };
        let mut args = vec![];
        for (k, v) in params {
            let val = if self.integers.contains(&k) {
                let Ok(n) = v.parse::<i64>() else {
                    return model::invalid(
                        vec!["path".into(), k],
                        "expected signed 64-bit integer",
                    );
                };
                make(Data::Number(BigRational::from_integer(n.into())), 0)
            } else {
                string(&v)
            };
            args.push((k, val))
        }
        let cookies = record(
            req.headers()
                .get_all("cookie")
                .iter()
                .filter_map(|v| v.to_str().ok())
                .flat_map(|s| s.split(';'))
                .filter_map(|s| s.trim().split_once('=').map(|(k, v)| (k.into(), v.into()))),
        );
        let method = string(req.method().as_str());
        let path = string(req.uri().path());
        let url = string(&req.uri().to_string());
        let headers = record(
            req.headers()
                .iter()
                .filter_map(|(k, v)| Some((k.to_string(), v.to_str().ok()?.into()))),
        );
        let payload = if let Some(prototype) = &self.model {
            let result = if matches!(&prototype.data, Data::Record(n, _) if n == "!swift:IncomingStream")
            {
                body(req, prototype, &self.scheduler).await
            } else {
                tokio::time::timeout(
                    Duration::from_secs(15),
                    body(req, prototype, &self.scheduler),
                )
                .await
                .unwrap_or_else(|_| Err(StatusCode::REQUEST_TIMEOUT.into_response()))
            };
            match result {
                Ok(v) => v,
                Err(e) => return e,
            }
        } else {
            Payload::Empty
        };
        let reader = if matches!(payload, Payload::Stream(_)) {
            let Some(reader) = self.scheduler.reader() else {
                return StatusCode::SERVICE_UNAVAILABLE.into_response();
            };
            Some(reader)
        } else {
            None
        };
        let Ok(permit) = self.scheduler.worker.clone().acquire_owned().await else {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        };
        // Dropping the HTTP future must wake a blocked reader, but must not
        // release native capacity while the blocking closure still owns it.
        let cancel = match &payload {
            Payload::Stream(value) => Some(input::CancelOnDrop(value.clone())),
            _ => None,
        };
        let job = tokio::task::spawn_blocking(move || {
            let _guards = (permit, reader);
            if self.scheduler.worker.is_closed() {
                return StatusCode::SERVICE_UNAVAILABLE.into_response();
            }
            let query = if let Some(q) = &self.contract.query {
                match model::decode(q, &model::fields_json(q, query), vec!["query".into()]) {
                    Ok(v) => v,
                    Err(e) => return *e,
                }
            } else {
                record(query.into_iter())
            };
            let payload = match payload {
                Payload::Empty => make(Data::Nothing, 0),
                Payload::Stream(v) => v,
                Payload::File(v) => v,
                other => {
                    let prototype = self.model.as_ref().expect("body prototype");
                    let json = match other {
                        Payload::Json(j) => j,
                        Payload::Form(values) => model::fields_json(prototype, values),
                        _ => unreachable!(),
                    };
                    match model::decode(prototype, &json, vec!["body".into()]) {
                        Ok(v) => v,
                        Err(e) => return *e,
                    }
                }
            };
            let request = make(
                Data::Record(
                    "Request".into(),
                    vec![
                        ("state".into(), self.state),
                        ("method".into(), method),
                        ("path".into(), path),
                        ("url".into(), url),
                        (
                            "params".into(),
                            make(Data::Record("Params".into(), args), 0),
                        ),
                        ("body".into(), payload),
                        ("query".into(), query),
                        ("cookies".into(), cookies),
                        ("headers".into(), headers),
                    ],
                ),
                0,
            );
            let response = self
                .pipeline
                .get()
                .expect("initialized before serving")
                .dispatch(self.handler, request, &self.contract);
            stream::attach(
                response,
                self.scheduler.worker,
                admission,
                self.contract.on_stream,
            )
        });
        let result = job.await;
        drop(cancel);
        result.unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
    }
}

async fn form_fields(req: Request, prototype: &Value) -> Result<Payload, Response> {
    use axum::extract::Multipart;
    if req
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("multipart/form-data"))
    {
        let mut form = Multipart::from_request(req, &())
            .await
            .map_err(|e| e.into_response())?;
        let schema = model::schema(prototype)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())?;
        let mut values = serde_json::Map::new();
        while let Some(mut field) = form.next_field().await.map_err(|e| e.into_response())? {
            let key = field
                .name()
                .ok_or_else(|| StatusCode::BAD_REQUEST.into_response())?
                .to_string();
            let rule = &schema["properties"][&key];
            let maximum = rule["x-maxBytes"].as_u64();
            let filename = field.file_name().map(str::to_owned);
            let content_type = field
                .content_type()
                .unwrap_or("application/octet-stream")
                .to_owned();
            let mut bytes = Vec::new();
            while let Some(chunk) = field.chunk().await.map_err(|e| e.into_response())? {
                if bytes
                    .len()
                    .checked_add(chunk.len())
                    .is_none_or(|len| len > maximum.unwrap_or(MAX_BYTES as u64) as usize)
                {
                    return Err(StatusCode::PAYLOAD_TOO_LARGE.into_response());
                }
                bytes.extend_from_slice(&chunk);
            }
            let item = if let Some(maximum) = maximum {
                use base64::{Engine, engine::general_purpose::STANDARD};
                if filename.is_none() || bytes.len() as u64 > maximum {
                    return Err(model::invalid(
                        vec!["body".into(), key],
                        "expected a file within its size limit",
                    ));
                }
                serde_json::json!({"filename":filename.unwrap(),"contentType":content_type,"base64":STANDARD.encode(bytes)})
            } else {
                if filename.is_some() {
                    return Err(model::invalid(
                        vec!["body".into(), key],
                        "unexpected file field",
                    ));
                }
                let data = String::from_utf8(bytes).map_err(|_| {
                    model::invalid(vec!["body".into(), key.clone()], "expected UTF-8 data")
                })?;
                model::fields_json(prototype, HashMap::from([(key.clone(), data)]))[&key].clone()
            };
            if values.insert(key.clone(), item).is_some() {
                return Err(model::invalid(
                    vec!["body".into(), key],
                    "duplicate form key",
                ));
            }
        }
        Ok(Payload::Json(serde_json::Value::Object(values)))
    } else {
        axum::Form::<HashMap<String, String>>::from_request(req, &())
            .await
            .map(|v| Payload::Form(v.0))
            .map_err(|e| e.into_response())
    }
}
