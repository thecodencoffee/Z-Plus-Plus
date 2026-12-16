//! Opaque route values and the synchronous ABI 2 callback boundary.
mod contract;
mod docs;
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
mod model;
mod request;
#[cfg(feature = "sqlite")]
pub(super) mod store;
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

type Handler = unsafe extern "C" fn(*const Value) -> *const Value;
#[derive(Debug, Clone)]
pub(super) struct Route {
    contract: Contract,
    method: Method,
    path: String,
    handler: Handler,
    integers: Vec<String>,
    model: Option<Arc<Value>>,
}
impl PartialEq for Route {
    fn eq(&self, r: &Self) -> bool {
        self.method == r.method
            && self.path == r.path
            && self.model == r.model
            && self.integers == r.integers
            && std::ptr::fn_addr_eq(self.handler, r.handler)
    }
}

// SAFETY contract: inputs are live borrowed handles. The compiler supplies a
// one-argument function with program lifetime and an owned return handle.
#[unsafe(no_mangle)]
unsafe extern "C" fn z_swift_route_v1(
    method: *const Value,
    path: *const Value,
    handler: Handler,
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
unsafe extern "C" fn z_swift_serve_v1(
    app: *const Value,
    port: *const Value,
    state: *const Value,
    line: u32,
) -> *const Value {
    let (items, info) = match &value(app).data {
        Data::Record(name, fields) if name == "!swift:Application" => (
            &fields[3].1.data,
            serde_json::json!({"title":text(&fields[0].1,line),"version":text(&fields[1].1,line),"description":text(&fields[2].1,line)}),
        ),
        data => (
            data,
            serde_json::json!({"title":"SwiftAPI","version":"1.0.0"}),
        ),
    };
    let Data::List(items) = items else {
        fail(line, "serve expects a list of routes")
    };
    let port = number(value(port), line);
    let port = port
        .is_integer()
        .then(|| port.to_integer().to_u16())
        .flatten()
        .unwrap_or_else(|| fail(line, "expected port 0 to 65535"));
    let port = std::env::var("ZPP_SWIFT_PORT").map_or(port, |v| {
        v.parse::<u16>()
            .unwrap_or_else(|_| fail(line, "invalid ZPP_SWIFT_PORT"))
    });
    let control = std::env::var_os("ZPP_SWIFT_CONTROL").map(std::path::PathBuf::from);
    let mut pipeline = lifecycle::Pipeline::default();
    let mut routes = vec![];
    for item in items {
        if !pipeline.register(item).unwrap_or_else(|e| fail(line, e)) {
            contract::collect(item, "", Contract::default(), &mut routes)
                .unwrap_or_else(|e| fail(line, e));
        }
    }
    pipeline.validate(&routes).unwrap_or_else(|e| fail(line, e));
    let state = owned(state);
    let active = Arc::new(std::sync::OnceLock::new());
    let worker = Arc::new(Semaphore::new(1));
    let router = router(routes, state.clone(), info, active.clone(), worker.clone())
        .unwrap_or_else(|e| fail(line, e));
    let events = live::Live::new();
    let router = events.clone().attach(router);
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap_or_else(|e| fail(line, e));
    let drain = std::env::var("ZPP_SWIFT_DRAIN_SECONDS").map_or(30, |s| {
        s.parse::<u64>()
            .ok()
            .filter(|n| (1..=3600).contains(n))
            .unwrap_or_else(|| fail(line, "ZPP_SWIFT_DRAIN_SECONDS must be 1..3600"))
    });
    let (active, context) = rt.block_on(async move {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
            .await
            .unwrap_or_else(|e| fail(line, e));
        let context = pipeline.start(state);
        if active.set(pipeline).is_err() {
            unreachable!()
        }
        eprintln!(
            "SwiftAPI listening on http://{}",
            listener.local_addr().unwrap_or_else(|e| fail(line, e))
        );
        if let Some(dir) = &control {
            let mut ready =
                std::fs::File::create_new(dir.join("ready")).unwrap_or_else(|e| fail(line, e));
            write!(
                ready,
                "{}",
                listener
                    .local_addr()
                    .unwrap_or_else(|e| fail(line, e))
                    .port()
            )
            .unwrap_or_else(|e| fail(line, e));
        }
        let (closing, closed) = tokio::sync::oneshot::channel();
        let server = axum::serve(listener, router)
            .with_graceful_shutdown(async move {
                let signal = tokio::signal::ctrl_c();
                tokio::pin!(signal);
                if let Some(dir) = control {
                    loop {
                        if dir.join("stop").exists()
                            || !dir.exists()
                            || tokio::time::timeout(
                                std::time::Duration::from_millis(50),
                                &mut signal,
                            )
                            .await
                            .is_ok()
                        {
                            break;
                        }
                    }
                } else {
                    let _ = signal.await;
                }
                events.stop();
                let _ = closing.send(());
            })
            .into_future();
        tokio::pin!(server);
        tokio::select! {
            result=&mut server=>result.unwrap_or_else(|e|fail(line,e)),
            _=closed=>{
                match tokio::time::timeout(std::time::Duration::from_secs(drain),server).await{
                    Ok(result)=>result.unwrap_or_else(|e|fail(line,e)),
                    Err(_)=>eprintln!("SwiftAPI network drain deadline reached")
                }
            }
        }
        (active, context)
    });
    // Cancel unfinished network futures and join blocking callbacks before releasing services.
    drop(rt);
    let mut pipeline = Arc::into_inner(active)
        .expect("router dropped")
        .into_inner()
        .expect("started");
    pipeline.stop(context);
    std::ptr::null()
}

fn router(
    routes: Vec<Route>,
    state: Arc<Value>,
    info: serde_json::Value,
    pipeline: Arc<std::sync::OnceLock<lifecycle::Pipeline>>,
    worker: Arc<Semaphore>,
) -> Result<Router, String> {
    let mut router = docs::attach(Router::new(), docs::document(&routes, info)?);
    let slots = Arc::new(Semaphore::new(32));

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
        let dispatch = request::Dispatch {
            contract: route.contract,
            pipeline: pipeline.clone(),
            handler: route.handler,
            state: state.clone(),
            integers: Arc::new(route.integers),
            model: route.model,
            slots: slots.clone(),
            worker: worker.clone(),
        };
        router = router.route(
            &route.path,
            on(filter, move |Path(params), Query(query), req| {
                dispatch.clone().handle(params, query, req)
            }),
        );
    }
    let limit = match std::env::var("ZPP_SWIFT_BODY_BYTES") {
        Ok(v) => v
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=MAX_BYTES).contains(n))
            .ok_or("ZPP_SWIFT_BODY_BYTES must be 1..16777216")?,
        Err(_) => 2 * 1024 * 1024,
    };
    router = router
        .layer(axum::extract::DefaultBodyLimit::max(limit))
        .layer(tower_http::limit::RequestBodyLimitLayer::new(limit));
    if std::env::var_os("ZPP_SWIFT_GZIP").is_some() {
        router = router.layer(tower_http::compression::CompressionLayer::new())
    }
    if let Ok(origin) = std::env::var("ZPP_SWIFT_ORIGIN") {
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
fn string(s: &str) -> Arc<Value> {
    make(Data::Text(s.into()), 0)
}

// All inputs borrowed, selected value retained for the caller.
#[unsafe(no_mangle)]
unsafe extern "C" fn z_swift_lookup_v1(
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
        unsafe { z_retain(fallback) }
    }
}
