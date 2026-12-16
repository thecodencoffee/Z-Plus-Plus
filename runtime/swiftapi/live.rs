//! Coalesced browser invalidations. No request values cross the socket.
use super::*;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use tokio::sync::watch;

#[derive(Clone)]
pub(super) struct Live(watch::Sender<bool>);
impl Live {
    pub fn new() -> Self {
        Self(watch::channel(false).0)
    }
    pub fn stop(&self) {
        self.0.send_replace(true);
    }
    pub fn attach(self, router: Router) -> Router {
        let events = self.clone();
        let capacity = Arc::new(Semaphore::new(128));
        router
            .route(
                "/_swift/live",
                axum::routing::get(move |ws: WebSocketUpgrade| {
                    let listener = events.0.subscribe();
                    let slot = capacity.clone().try_acquire_owned();
                    async move {
                        let Ok(permit) = slot else {
                            return StatusCode::SERVICE_UNAVAILABLE.into_response();
                        };
                        ws.max_message_size(1024)
                            .on_upgrade(move |socket| async move {
                                let _permit = permit;
                                listen(socket, listener).await
                            })
                    }
                }),
            )
            .layer(axum::middleware::from_fn(
                move |req: axum::extract::Request, next: axum::middleware::Next| {
                    let events = self.clone();
                    async move {
                        let write = matches!(
                            *req.method(),
                            Method::POST | Method::PUT | Method::DELETE | Method::PATCH
                        );
                        let response = next.run(req).await;
                        if write && response.status().is_success() {
                            events.0.send_if_modified(|closed| !*closed);
                        }
                        response
                    }
                },
            ))
    }
}
async fn listen(mut socket: WebSocket, mut rx: watch::Receiver<bool>) {
    loop {
        if *rx.borrow_and_update() {
            break;
        }
        let send = socket.send(Message::Text("refresh".into()));
        if !matches!(
            tokio::time::timeout(std::time::Duration::from_secs(3), send).await,
            Ok(Ok(()))
        ) {
            break;
        }
        tokio::select! {
        changed=rx.changed()=>if changed.is_err(){break},
        _=socket.recv()=>break,
        }
    }
}
