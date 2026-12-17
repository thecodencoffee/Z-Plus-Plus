//! Baseline only. One event loop, one path parameter, one JSON response.
use axum::{Json, Router, extract::Path, routing::get};
#[tokio::main(flavor = "current_thread")]
async fn main() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    eprintln!("http://{}", listener.local_addr().unwrap());
    let app = Router::new().route(
        "/items/{id}",
        get(async |Path(id): Path<i64>| {
            Json(serde_json::json!({"id":id,"title":format!("Item {id}")}))
        }),
    );
    axum::serve(listener, app).await.unwrap();
}
