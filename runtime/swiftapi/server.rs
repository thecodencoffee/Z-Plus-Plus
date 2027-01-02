//! Prepare all listeners before invoking startup hooks. All listeners share
//! bounded callback capacity but own their routes, dependencies and live notifications.
use super::*;
type Active = Arc<std::sync::OnceLock<lifecycle::Pipeline>>;
struct Site {
    active: Active,
    pipeline: lifecycle::Pipeline,
    events: live::Live,
    state: Arc<Value>,
    router: Router,
    port: u16,
}

fn prepare(
    app: &Value,
    port: u16,
    state: Arc<Value>,
    scheduler: &scheduler::Scheduler,
    line: u32,
) -> Site {
    let (items, info) = match &app.data {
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
    let mut pipeline = lifecycle::Pipeline::default();
    let mut routes = vec![];
    for item in items {
        if !pipeline.register(item).unwrap_or_else(|e| fail(line, e)) {
            contract::collect(item, "", Contract::default(), &mut routes)
                .unwrap_or_else(|e| fail(line, e));
        }
    }
    pipeline.validate(&routes).unwrap_or_else(|e| fail(line, e));

    let active = Arc::new(std::sync::OnceLock::new());

    let router = router(
        routes,
        state.clone(),
        info,
        active.clone(),
        scheduler.clone(),
    )
    .unwrap_or_else(|e| fail(line, e));
    let events = live::Live::new();
    let router = events.clone().attach(router);

    Site {
        active,
        pipeline,
        events,
        state,
        router,
        port,
    }
}
fn port_number(port: &Value, line: u32) -> u16 {
    let n = number(port, line);
    n.is_integer()
        .then(|| n.to_integer().to_u16())
        .flatten()
        .unwrap_or_else(|| fail(line, "expected port 0 to 65535"))
}

pub(super) fn run(app: &Value, port: &Value, state: Arc<Value>, line: u32) {
    // A nested server would recursively allocate a new executor and listener set.
    if tokio::runtime::Handle::try_current().is_ok() {
        fail(line, "serve cannot run inside a SwiftAPI callback")
    }
    let port = port_number(port, line);
    let port = std::env::var("HYDROGEN_SWIFT_PORT").map_or(port, |v| {
        v.parse::<u16>()
            .unwrap_or_else(|_| fail(line, "invalid HYDROGEN_SWIFT_PORT"))
    });
    let control = std::env::var_os("HYDROGEN_SWIFT_CONTROL").map(std::path::PathBuf::from);
    let seconds = |name: &str, default: u64| {
        std::env::var(name).map_or(default, |s| {
            s.parse::<u64>()
                .ok()
                .filter(|n| (1..=3600).contains(n))
                .unwrap_or_else(|| fail(line, format!("{name} must be 1..3600")))
        })
    };
    let scheduler = scheduler::Scheduler::new(std::time::Duration::from_secs(seconds(
        "HYDROGEN_SWIFT_REQUEST_SECONDS",
        90,
    )));
    let mut sites = vec![];
    if let Data::Record(kind, f) = &app.data
        && kind == "!swift:Cluster"
    {
        sites.push(prepare(&f[0].1, port, state, &scheduler, line));
        let Data::List(listeners) = &f[1].1.data else {
            fail(line, "Cluster expects a list of listeners")
        };
        for item in listeners {
            let Data::Record(n, fields) = &item.data else {
                fail(line, "expected Listener")
            };
            if n != "!swift:Listener" {
                fail(line, "expected Listener")
            }
            let secondary = port_number(&fields[1].1, line);
            let secondary = if control.is_some() && port == 0 {
                0
            } else {
                secondary
            };
            sites.push(prepare(
                &fields[0].1,
                secondary,
                fields[2].1.clone(),
                &scheduler,
                line,
            ))
        }
    } else {
        sites.push(prepare(app, port, state, &scheduler, line))
    }
    let rt = tokio::runtime::Builder::new_current_thread()
        .max_blocking_threads(8)
        .enable_all()
        .build()
        .unwrap_or_else(|e| fail(line, e));
    let drain = seconds("HYDROGEN_SWIFT_DRAIN_SECONDS", 30);

    let cleanup = scheduler.cleanup.clone();
    let shutdown = cleanup.clone();
    let active = rt.block_on(async move {
        let mut bound = vec![];
        let sockets = Arc::new(Semaphore::new(256));
        for site in sites {
            let listener = tokio::net::TcpListener::bind(("127.0.0.1", site.port))
                .await
                .unwrap_or_else(|e| fail(line, format!("cannot bind port {}: {e}", site.port)));
            bound.push((site, listener));
        }
        let (stop, _) = tokio::sync::watch::channel(false);
        let (force, _) = tokio::sync::watch::channel(false);
        let mut active: Vec<(Active, Arc<Value>, live::Live)> = vec![];
        let mut servers = vec![];
        let mut addresses = vec![];
        for (mut site, listener) in bound {
            let context = match site.pipeline.start(site.state, &cleanup).await {
                Ok(context) => context,
                Err(reason) => {
                    drop(servers);
                    for (previous, context, _) in active.into_iter().rev() {
                        let mut pipeline = Arc::into_inner(previous)
                            .expect("router dropped")
                            .into_inner()
                            .expect("started");
                        pipeline.stop(context, &cleanup).await;
                    }
                    fail(line, reason)
                }
            };
            assert!(site.active.set(site.pipeline).is_ok());
            addresses.push(listener.local_addr().unwrap_or_else(|e| fail(line, e)));
            active.push((site.active, context, site.events));
            let mut closing = stop.subscribe();
            servers.push(
                axum::serve(
                    super::scheduler::Listener(listener, sockets.clone(), force.subscribe()),
                    site.router,
                )
                .with_graceful_shutdown(async move {
                    let _ = closing.changed().await;
                })
                .into_future(),
            );
        }
        for addr in &addresses {
            eprintln!("SwiftAPI listening on http://{addr}")
        }
        if let Some(dir) = &control {
            let mut ready =
                std::fs::File::create_new(dir.join("ready")).unwrap_or_else(|e| fail(line, e));
            write!(ready, "{}", addresses[0].port()).unwrap_or_else(|e| fail(line, e));
        }
        let closing = async move {
            let signal = tokio::signal::ctrl_c();
            tokio::pin!(signal);
            if let Some(dir) = control {
                while !dir.join("stop").exists() && dir.exists() {
                    if tokio::time::timeout(std::time::Duration::from_millis(50), &mut signal)
                        .await
                        .is_ok()
                    {
                        break;
                    }
                }
            } else {
                let _ = signal.await;
            }
        };
        let servers = futures_util::future::try_join_all(servers);
        tokio::pin!(servers);
        tokio::select! {
            result=&mut servers=>{result.unwrap_or_else(|e|fail(line,e));},
            _=closing=>{
                scheduler.stop();
                for (_,_,events) in &active{events.stop()}
                stop.send_replace(true);
                match tokio::time::timeout(std::time::Duration::from_secs(drain),servers).await{
                    Ok(result)=>{result.unwrap_or_else(|e|fail(line,e));},
                    Err(_)=>{
                        eprintln!("SwiftAPI network drain deadline reached");
                        force.send_replace(true);
                    }
                }
            }
        }
        scheduler.drain().await;
        active
    });
    drop(rt);
    let rt = tokio::runtime::Builder::new_current_thread()
        .max_blocking_threads(2)
        .enable_all()
        .build()
        .unwrap_or_else(|e| fail(line, e));
    for (active, context, _) in active.into_iter().rev() {
        let mut pipeline = Arc::into_inner(active)
            .expect("router dropped")
            .into_inner()
            .expect("started");
        rt.block_on(pipeline.stop(context, &shutdown));
    }
}
