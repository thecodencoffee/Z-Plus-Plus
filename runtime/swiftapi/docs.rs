//! OpenAPI operations are built from the same normalized paths and body models as dispatch.
use super::*;
use serde_json::{Value as Json, json};
pub(super) fn document(routes: &[Route], info: Json) -> Result<Json, String> {
    let mut paths = json!({});
    for r in routes {
        let params = r
            .path
            .split('/')
            .filter_map(|s| s.strip_prefix('{')?.strip_suffix('}'))
            .map(|key| {
                let schema = if r.integers.iter().any(|s| s == key) {
                    json!({"type":"integer","format":"int64"})
                } else {
                    json!({"type":"string"})
                };
                json!({"name":key,"in":"path","required":true,"schema":schema})
            })
            .collect::<Vec<_>>();
        let mut op = json!({"parameters":params,"responses":{"200":{"description":"Handler response"},"204":{"description":"Empty response"},"default":{"description":"Application-defined status"},"422":{"description":"Validation failed"},"503":{"description":"Busy"}}});
        if let Some(body) = &r.model {
            op["requestBody"] = json!({"required":true,"content":{"application/json":{"schema":model::schema(body)?}}})
        }
        paths[&r.path][r.method.as_str().to_ascii_lowercase()] = op;
    }
    Ok(json!({"openapi":"3.1.0","info":info,"paths":paths}))
}
pub(super) fn attach(router: Router, spec: Json) -> Router {
    use axum::{response::Html, routing::get};
    let spec = Arc::new(spec);
    router
        .route(
            "/openapi.json",
            get(move || {
                let spec = spec.clone();
                async move { axum::Json((*spec).clone()) }
            }),
        )
        .route("/docs", get(async || Html(include_str!("docs.html"))))
        .route("/redoc", get(async || Html(include_str!("reference.html"))))
}
