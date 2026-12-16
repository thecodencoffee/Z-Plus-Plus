//! Opaque route values and the synchronous ABI 2 callback boundary.
mod docs;
mod model;
mod request;
#[cfg(feature = "sqlite")]
pub(super) mod store;
mod ui;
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
        Data::Route(Route {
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
        }),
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
    let routes = items
        .iter()
        .map(|v| match &v.data {
            Data::Route(route) => route.clone(),
            _ => fail(line, "application contains a non-route value"),
        })
        .collect::<Vec<_>>();
    let router = router(routes, owned(state), info).unwrap_or_else(|e| fail(line, e));
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap_or_else(|e| fail(line, e));
    rt.block_on(async move {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
            .await
            .unwrap_or_else(|e| fail(line, e));
        eprintln!(
            "SwiftAPI listening on http://{}",
            listener.local_addr().unwrap_or_else(|e| fail(line, e))
        );
        axum::serve(listener, router)
            .with_graceful_shutdown(async {
                let _ = tokio::signal::ctrl_c().await;
            })
            .await
            .unwrap_or_else(|e| fail(line, e));
    });
    std::ptr::null()
}

fn router(
    routes: Vec<Route>,
    state: Arc<Value>,
    info: serde_json::Value,
) -> Result<Router, String> {
    let mut router = docs::attach(Router::new(), docs::document(&routes, info)?);
    let slots = Arc::new(Semaphore::new(32));
    let worker = Arc::new(Semaphore::new(1));
    let mut seen = HashSet::new();
    let mut patterns = HashMap::new();
    for route in routes {
        let shape = route
            .path
            .split('/')
            .map(|s| if s.starts_with('{') { "{}" } else { s })
            .collect::<Vec<_>>()
            .join("/");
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
