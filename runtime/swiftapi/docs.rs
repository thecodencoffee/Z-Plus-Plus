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
        let c = &r.contract;
        if !c.summary.is_empty() {
            op["summary"] = json!(c.summary)
        }
        if !c.tag.is_empty() {
            op["tags"] = json!([c.tag])
        }
        if let Some(q) = &c.query {
            let schema = model::schema(q)?;
            let props = schema["properties"]
                .as_object()
                .ok_or("query model must be a record")?;
            for (key, field) in props {
                let required = schema["required"]
                    .as_array()
                    .is_some_and(|v| v.iter().any(|k| k == key));
                op["parameters"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"in":"query","name":key,"required":required,"schema":field}));
            }
        }
        if let Some(status) = c.status {
            let responses = op["responses"].as_object_mut().unwrap();
            responses.remove("200");
            responses.remove("204");
            let mut result =
                json!({"description":status.canonical_reason().unwrap_or("Successful response")});
            if let Some(output) = &c.output {
                result["content"] = json!({"application/json":{"schema":model::schema(output)?}})
            }
            responses.insert(status.as_str().into(), result);
        }
        if let Some(body) = &r.model {
            let item = json!({"schema":model::schema(body)?});
            let content = if matches!(&body.data,Data::Record(n,_) if n=="!swift:IncomingStream") {
                json!({"application/octet-stream":item})
            } else if matches!(&body.data,Data::Record(n,_) if n=="!swift:MultipartStream") {
                json!({"multipart/form-data":item})
            } else if matches!(&body.data,Data::Record(n,_) if n=="!swift:Upload") {
                json!({"application/octet-stream":item,"multipart/form-data":{"schema":{"type":"object","required":["file"],"properties":{"file":item["schema"]},"additionalProperties":false}}})
            } else if matches!(&body.data,Data::Record(n,_) if n=="!swift:Form") {
                json!({"application/x-www-form-urlencoded":item,"multipart/form-data":item})
            } else {
                json!({"application/json":item})
            };
            op["requestBody"] = json!({"required":true,"content":content});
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
