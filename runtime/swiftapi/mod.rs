//! Opaque route values and the synchronous ABI 3 callback boundary.
mod contract;
mod docs;
mod forms;
pub(super) mod input;
mod lifecycle;
mod live;
use contract::Contract;
pub(crate) use lifecycle::Callback;
fn as_text(v: &Value) -> Result<&str, String> {
    match &v.data {
        Data::Text(s) => Ok(s),
        _ => Err("expected text".into()),
    }
}
mod layout;
mod model;
pub(super) mod multipart;
mod reactive;
mod request;
mod scheduler;
mod server;
#[cfg(feature = "sqlite")]
pub(super) mod store;
mod stream;
mod style;
mod ui;
mod widgets;
use super::*;
use axum::{
    Router,
    extract::{Path, Query},
    http::{Method, StatusCode},
    response::{IntoResponse, Response},
    routing::{MethodFilter, on},
};
use std::collections::{HashMap, HashSet};
use tokio::sync::Semaphore;

type AsyncHandler = unsafe extern "C" fn(*const Value) -> *mut future::Frame;
type Handler = unsafe extern "C" fn(*const Value) -> *const Value;
#[derive(Debug, Clone)]
pub(super) struct Route {
    contract: Contract,
    method: Method,
    path: String,
    handler: Callback,
    integers: Vec<String>,
    model: Option<Arc<Value>>,
}
impl PartialEq for Route {
    fn eq(&self, r: &Self) -> bool {
        self.method == r.method
            && self.path == r.path
            && self.model == r.model
            && self.integers == r.integers
            && self.handler == r.handler
    }
}

// SAFETY contract: inputs are live borrowed handles. The compiler supplies a
// one-argument function with program lifetime and an owned return handle.
#[unsafe(no_mangle)]
unsafe extern "C" fn hydrogen_swift_route_v1(
    method: *const Value,
    path: *const Value,
    handler: Handler,
    prototype: *const Value,
    line: u32,
) -> *const Value {
    route(method, path, Callback::Sync(handler), prototype, line)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hydrogen_swift_route_async_v1(
    method: *const Value,
    path: *const Value,
    handler: AsyncHandler,
    prototype: *const Value,
    line: u32,
) -> *const Value {
    route(method, path, Callback::Async(handler), prototype, line)
}

fn route(
    method: *const Value,
    path: *const Value,
    handler: Callback,
    prototype: *const Value,
    line: u32,
) -> *const Value {
    put(
        Data::Route(Box::new(Route {
            contract: Contract::default(),
            method: text(value(method), line)
                .parse()
                .unwrap_or_else(|_| fail(line, "invalid method")),
            path: text(value(path), line).replace(":int}", "}"),
            integers: text(value(path), line)
                .split('/')
                .filter_map(|p| Some(p.strip_prefix('{')?.strip_suffix(":int}")?.to_owned()))
                .collect(),
            model: (!prototype.is_null()).then(|| owned(prototype)),
            handler,
        })),
        line,
    )
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hydrogen_swift_serve_v1(
    app: *const Value,
    port: *const Value,
    state: *const Value,
    line: u32,
) -> *const Value {
    server::run(value(app), value(port), owned(state), line);
    std::ptr::null()
}

fn router(
    routes: Vec<Route>,
    state: Arc<Value>,
    info: serde_json::Value,
    pipeline: Arc<std::sync::OnceLock<lifecycle::Pipeline>>,
    scheduler: scheduler::Scheduler,
) -> Result<Router, String> {
    let mut router = docs::attach(Router::new(), docs::document(&routes, info)?);

    let mut seen = HashSet::new();
    let mut patterns = HashMap::new();
    for route in routes {
        let shape = route
            .path
            .split('/')
            .map(|s| if s.starts_with('{') { "{}" } else { s })
            .collect::<Vec<_>>()
            .join("/");
        if route.path == "/_swift/live" {
            return Err("/_swift/live is reserved for SwiftUI".into());
        }
        if patterns
            .insert(shape, route.path.clone())
            .is_some_and(|p| p != route.path)
            || !seen.insert((route.method.clone(), route.path.clone()))
        {
            return Err(format!(
                "duplicate or conflicting route {} {}",
                route.method, route.path
            ));
        }
        let filter = MethodFilter::try_from(route.method).map_err(|_| "unsupported method")?;
        let body_limit = if let Some(prototype) = &route.model {
            if matches!(&prototype.data, Data::Record(n, _) if n == "!swift:IncomingStream") {
                input::limits(prototype)?.1
            } else if matches!(&prototype.data, Data::Record(n, _) if n == "!swift:MultipartStream")
            {
                input::multipart_limits(prototype)?.1
            } else {
                configured_body_limit()?
            }
        } else {
            configured_body_limit()?
        };
        let dispatch = request::Dispatch {
            contract: route.contract,
            pipeline: pipeline.clone(),
            handler: route.handler,
            state: state.clone(),
            integers: Arc::new(route.integers),
            model: route.model,
            scheduler: scheduler.clone(),
        };
        router = router.route(
            &route.path,
            on(filter, move |Path(params), Query(query), req| {
                dispatch.clone().handle(params, query, req)
            })
            .layer(tower_http::limit::RequestBodyLimitLayer::new(body_limit)),
        );
    }
    let limit = configured_body_limit()?;
    router = router.layer(axum::extract::DefaultBodyLimit::max(limit));
    if std::env::var_os("HYDROGEN_SWIFT_GZIP").is_some() {
        router = router.layer(tower_http::compression::CompressionLayer::new())
    }
    if let Ok(origin) = std::env::var("HYDROGEN_SWIFT_ORIGIN") {
        let uri = origin
            .parse::<axum::http::Uri>()
            .map_err(|_| "invalid CORS origin")?;
        if !matches!(uri.scheme_str(), Some("http" | "https"))
            || uri.authority().is_none()
            || uri.path() != "/"
            || uri.query().is_some()
        {
            return Err("expected one http(s) origin".into());
        }
        let header = origin
            .parse::<axum::http::HeaderValue>()
            .map_err(|_| "invalid CORS origin")?;
        router = router.layer(
            tower_http::cors::CorsLayer::new()
                .allow_origin(header)
                .allow_methods([
                    Method::GET,
                    Method::POST,
                    Method::PUT,
                    Method::DELETE,
                    Method::PATCH,
                    Method::HEAD,
                    Method::OPTIONS,
                ])
                .allow_headers([axum::http::header::CONTENT_TYPE]),
        );
    }
    Ok(router.layer(axum::middleware::from_fn(request::observe)))
}
fn configured_body_limit() -> Result<usize, String> {
    match std::env::var("HYDROGEN_SWIFT_BODY_BYTES") {
        Ok(v) => v
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=MAX_BYTES).contains(n))
            .ok_or_else(|| "HYDROGEN_SWIFT_BODY_BYTES must be 1..16777216".into()),
        Err(_) => Ok(2 * 1024 * 1024),
    }
}
fn string(s: &str) -> Arc<Value> {
    make(Data::Text(s.into()), 0)
}

// All inputs borrowed, selected value retained for the caller.
#[unsafe(no_mangle)]
unsafe extern "C" fn hydrogen_swift_lookup_v1(
    record: *const Value,
    key: *const Value,
    fallback: *const Value,
    line: u32,
) -> *const Value {
    let Data::Record(_, fields) = &value(record).data else {
        fail(line, "lookup expects a record")
    };
    let name = text(value(key), line);
    if let Some((_, v)) = fields.iter().find(|(k, _)| k == name) {
        Arc::into_raw(v.clone())
    } else {
        unsafe { hydrogen_retain(fallback) }
    }
}
