//! HTTP extraction, request admission, and serialized native dispatch.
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
    pub slots: Arc<Semaphore>,
    pub worker: Arc<Semaphore>,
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

async fn body(req: Request, prototype: &Value) -> Result<Arc<Value>, Response> {
    if matches!(&prototype.data,Data::Record(n,_) if n=="!swift:Form") {
        let form = tokio::time::timeout(Duration::from_secs(15), form_fields(req))
            .await
            .map_err(|_| StatusCode::REQUEST_TIMEOUT.into_response())??;
        return model::decode(
            prototype,
            &model::fields_json(prototype, form),
            vec!["body".into()],
        )
        .map_err(|e| *e);
    }
    let parsed = tokio::time::timeout(
        Duration::from_secs(15),
        axum::Json::<serde_json::Value>::from_request(req, &()),
    )
    .await
    .map_err(|_| StatusCode::REQUEST_TIMEOUT.into_response())?;
    let axum::Json(json)=parsed.map_err(|e|(e.status(),axum::Json(serde_json::json!({"detail":[{"location":["body"],"message":"expected JSON within size limit","type":"invalid_json"}]}))).into_response())?;
    model::decode(prototype, &json, vec!["body".into()]).map_err(|e| *e)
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
        let Ok(slot) = self.slots.try_acquire_owned() else {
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
        let query = if let Some(q) = &self.contract.query {
            match model::decode(q, &model::fields_json(q, query), vec!["query".into()]) {
                Ok(v) => v,
                Err(e) => return *e,
            }
        } else {
            record(query.into_iter())
        };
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
        let payload = if let Some(prototype) = self.model {
            match body(req, &prototype).await {
                Ok(v) => v,
                Err(e) => return e,
            }
        } else {
            make(Data::Nothing, 0)
        };
        let permit = self
            .worker
            .acquire_owned()
            .await
            .expect("worker remains open");
        tokio::task::spawn_blocking(move || {
            let _guards = (slot, permit);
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
            self.pipeline
                .get()
                .expect("initialized before serving")
                .dispatch(self.handler, request, &self.contract)
        })
        .await
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
    }
}

async fn form_fields(req: Request) -> Result<HashMap<String, String>, Response> {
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
        let mut values = HashMap::new();
        while let Some(field) = form.next_field().await.map_err(|e| e.into_response())? {
            let key = field
                .name()
                .ok_or_else(|| StatusCode::BAD_REQUEST.into_response())?
                .to_string();
            let bytes = field.bytes().await.map_err(|e| e.into_response())?;
            let data = String::from_utf8(bytes.to_vec()).map_err(|_| {
                model::invalid(vec!["body".into(), key.clone()], "expected UTF-8 data")
            })?;
            if values.insert(key.clone(), data).is_some() {
                return Err(model::invalid(
                    vec!["body".into(), key],
                    "duplicate form key",
                ));
            }
        }
        Ok(values)
    } else {
        axum::Form::<HashMap<String, String>>::from_request(req, &())
            .await
            .map(|v| v.0)
            .map_err(|e| e.into_response())
    }
}
