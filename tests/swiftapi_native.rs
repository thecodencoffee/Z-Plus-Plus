//! Build the feature-enabled runtime before running this separate native gate.
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    process::{Child, Command, Stdio},
    time::Duration,
};
struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn request(addr: &str, method: &str, path: &str, body: &str, status: u16) -> String {
    exchange(
        addr,
        method,
        path,
        body,
        status,
        "Content-Type: application/json",
    )
}
fn exchange(
    addr: &str,
    method: &str,
    path: &str,
    body: &str,
    status: u16,
    headers: &str,
) -> String {
    let mut conn = TcpStream::connect(addr).unwrap();
    conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(conn,"{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n{headers}\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
    let mut result = String::new();
    conn.read_to_string(&mut result).unwrap();
    assert!(
        result.starts_with(&format!("HTTP/1.1 {status} ")),
        "{result}"
    );
    result.split_once("\r\n\r\n").unwrap().1.into()
}
#[test]
#[ignore = "requires SwiftAPI runtime and HYDROGEN_LLC on Linux or HYDROGEN_CLANG on Windows"]
fn native_http() {
    let build_start = std::time::Instant::now();
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("main.z");
    let exe = tmp.path().join("app.exe");
    fs::write(
        &src,
        include_str!("../examples/swiftapi/catalog.z").replace("app, 8000.", "app, 0."),
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO_BIN_EXE_hydrogen"))
            .arg("build")
            .arg(src)
            .arg("-o")
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    let compile = build_start.elapsed();
    let bytes = fs::metadata(&exe).unwrap().len();
    let launch = std::time::Instant::now();
    let mut child = Server(Command::new(exe).stderr(Stdio::piped()).spawn().unwrap());
    let mut reader = BufReader::new(child.0.stderr.take().unwrap());
    let mut startup = String::new();
    reader.read_line(&mut startup).unwrap();
    let addr = startup
        .trim()
        .strip_prefix("SwiftAPI listening on http://")
        .expect(&startup);
    if std::env::var_os("HYDROGEN_SWIFT_BENCH").is_some() {
        eprintln!(
            "catalog compile={compile:?} executable={bytes} bytes startup={:?}",
            launch.elapsed()
        );
    }
    assert_eq!(request(addr, "GET", "/items/profile", "", 200), "Profile");
    assert_eq!(
        request(addr, "GET", "/items/42", "", 200),
        r#"{"id":42,"title":"Item 42"}"#
    );
    assert!(request(addr, "GET", "/items/bad", "", 422).contains(r#"["path","id"]"#));
    request(addr, "GET", "/missing", "", 404);
    request(addr, "DELETE", "/items/42", "", 405);
    let valid = r#"{"name":"Desk","quantity":2}"#;
    assert_eq!(request(addr, "POST", "/items", valid, 200), valid);
    assert!(
        request(addr, "POST", "/items", r#"{"name":"Desk"}"#, 422)
            .contains(r#"["body","quantity"]"#)
    );
    request(addr, "POST", "/items", "{", 400);
    let spec: serde_json::Value =
        serde_json::from_str(&request(addr, "GET", "/openapi.json", "", 200)).unwrap();
    assert_eq!(
        spec["paths"]["/items/{id}"]["get"]["parameters"][0]["schema"]["type"],
        "integer"
    );
    assert_eq!(
        spec["paths"]["/items"]["post"]["requestBody"]["content"]["application/json"]["schema"]["properties"]
            ["quantity"]["type"],
        "integer"
    );
    assert!(request(addr, "GET", "/docs", "", 200).contains("Send request"));
    request(addr, "GET", "/redoc", "", 200);
    if std::env::var_os("HYDROGEN_SWIFT_BENCH").is_some() {
        for path in ["/items/profile", "/items/42", "/openapi.json"] {
            bench(addr, "GET", path, "", 1);
        }
        bench(addr, "GET", "/", "", 1);
        bench(addr, "POST", "/items", valid, 1);
        bench(addr, "GET", "/items/42", "", 8);
        #[cfg(target_os = "linux")]
        if let Ok(status) = fs::read_to_string(format!("/proc/{}/status", child.0.id()))
            && let Some(peak) = status.lines().find(|s| s.starts_with("VmHWM:"))
        {
            eprintln!("catalog {peak}")
        }
    }
    #[cfg(unix)]
    {
        assert!(
            Command::new("kill")
                .arg("-INT")
                .arg(child.0.id().to_string())
                .status()
                .unwrap()
                .success()
        );
        for _ in 0..100 {
            if let Some(status) = child.0.try_wait().unwrap() {
                assert!(status.success());
                return;
            }
            std::thread::sleep(Duration::from_millis(30))
        }
        panic!("server failed to stop")
    }
}

#[test]
#[ignore = "requires SQLite runtime and LLVM"]
fn persistent_products() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("products.z");
    let exe = tmp.path().join("products.exe");
    fs::write(
        &src,
        include_str!("../examples/swiftapi/products.z")
            .replace("app, 8000,", "app, 0,")
            .replace(
                "products.db",
                if std::env::var_os("HYDROGEN_TEST_POSTGRES").is_some() {
                    "postgres:products"
                } else {
                    "products.db"
                },
            ),
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO_BIN_EXE_hydrogen"))
            .arg("build")
            .arg(src)
            .arg("-o")
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    let mut item_path = String::new();
    for first in [true, false] {
        let mut child = Server(
            Command::new(&exe)
                .current_dir(tmp.path())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let mut reader = BufReader::new(child.0.stderr.take().unwrap());
        let mut startup = String::new();
        reader.read_line(&mut startup).unwrap();
        let addr = startup
            .trim()
            .strip_prefix("SwiftAPI listening on http://")
            .expect(&startup);
        let item = r#"{"name":"Desk","quantity":2}"#;
        if first {
            request(
                addr,
                "POST",
                "/products",
                r#"{"name":"Desk","quantity":-1}"#,
                422,
            );
            let posted = request(addr, "POST", "/products", item, 201);
            assert!(posted.contains(item), "{posted}");
            let entry: serde_json::Value = serde_json::from_str(&posted).unwrap();
            item_path = format!("/products/{}", entry["id"].as_i64().unwrap());
        } else {
            assert!(request(addr, "GET", "/products", "", 200).contains(item));
            assert!(request(addr, "GET", &item_path, "", 200).contains(item));
            if std::env::var_os("HYDROGEN_SWIFT_BENCH").is_some() {
                bench(addr, "GET", &item_path, "", 1)
            }
            let replacement = r#"{"name":"Lamp","quantity":1}"#;
            assert!(request(addr, "PUT", &item_path, replacement, 200).contains(replacement));
            assert!(request(addr, "GET", &item_path, "", 200).contains(replacement));
            request(addr, "DELETE", &item_path, "", 204);
            request(addr, "GET", &item_path, "", 404);
            assert_eq!(request(addr, "GET", "/products", "", 200), "[]");
        }
    }
    if std::env::var_os("HYDROGEN_TEST_POSTGRES").is_some() {
        postgres_query();
    }
}

#[test]
#[ignore = "requires SwiftAPI runtime and native linker"]
fn contracts_and_services() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("contracts.z");
    let exe = tmp.path().join("contracts.exe");
    let source = include_str!("../examples/swiftapi/contracts.z").replace("app, 8000.", "app, 0.");
    let source = source
        .replace(
            "Function chunk using index.",
            r#"Function endless using index.
    Return "still connected".
End function.
Function listen using request.
    Return new Stream from web with "text/plain", (call callback from web with endless).
End function.
Function chunk using index."#,
        )
        .replace(
            "Let app be list of check,",
            r#"Let longRoute be call route from web with "GET", "/long", listen.
Let watched be new OnStream from web with longRoute, (call callback from web with ended).
Let app be list of watched, check,"#,
        );
    fs::write(&src, &source).unwrap();
    fs::write(tmp.path().join("guide.txt"), "streamed bytes").unwrap();
    let build = |exe: &std::path::Path| {
        assert!(
            Command::new(env!("CARGO_BIN_EXE_hydrogen"))
                .arg("build")
                .arg(&src)
                .arg("-o")
                .arg(exe)
                .status()
                .unwrap()
                .success()
        )
    };
    build(&exe);
    let mut server = Server(
        Command::new(&exe)
            .env("HYDROGEN_SWIFT_ASSETS", tmp.path())
            .env("HYDROGEN_SWIFT_BODY_BYTES", "1024")
            .env("HYDROGEN_SWIFT_GZIP", "1")
            .env("HYDROGEN_SWIFT_ORIGIN", "https://example.org")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut startup = String::new();
    let mut reader = BufReader::new(server.0.stderr.take().unwrap());
    reader.read_line(&mut startup).unwrap();
    let addr = startup
        .trim()
        .strip_prefix("SwiftAPI listening on http://")
        .expect(&startup);
    assert_eq!(
        request(addr, "GET", "/v1/search", "", 200),
        r#"{"label":"catalog!","page":1,"phrase":null}"#
    );
    assert_eq!(
        request(addr, "GET", "/v1/search?page=5&phrase=", "", 200),
        r#"{"label":"catalog!","page":5,"phrase":""}"#
    );
    let mut compressed = TcpStream::connect(addr).unwrap();
    compressed
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    write!(compressed,"GET /openapi.json HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nOrigin: https://example.org\r\nAccept-Encoding: gzip\r\n\r\n").unwrap();
    let mut bytes = vec![];
    compressed.read_to_end(&mut bytes).unwrap();
    let head = String::from_utf8_lossy(&bytes).to_ascii_lowercase();
    for key in [
        "access-control-allow-origin: https://example.org",
        "content-encoding: gzip",
        "x-request-id:",
        "server-timing:",
    ] {
        assert!(head.contains(key), "{key}")
    }
    for page in ["0", "51", "oops"] {
        assert!(request(addr, "GET", &format!("/v1/search?page={page}"), "", 422).contains("page"))
    }
    assert_eq!(request(addr, "GET", "/blocked", "", 403), "Forbidden");
    assert_eq!(
        exchange(addr, "GET", "/theme", "", 200, "Cookie: theme=dark"),
        "dark"
    );
    assert!(request(addr, "GET", "/guide", "", 200).contains("streamed bytes"));
    assert_eq!(request(addr, "POST", "/check", r#""7""#, 200), "7");
    assert!(request(addr, "POST", "/check", "0", 422).contains("Quantity must be positive"));
    request(addr, "POST", "/check", r#""not numeric""#, 422);
    let uploaded = exchange(
        addr,
        "POST",
        "/upload",
        "a\0b",
        200,
        "Content-Type: application/octet-stream",
    );
    assert!(uploaded.contains("YQBi"));
    exchange(
        addr,
        "POST",
        "/upload",
        &"x".repeat(33),
        413,
        "Content-Type: application/octet-stream",
    );
    let multipart = exchange(
        addr,
        "POST",
        "/upload",
        "--abc\r\nContent-Disposition: form-data; name=\"file\"; filename=\"book.bin\"\r\nContent-Type: application/octet-stream\r\n\r\na\0b\r\n--abc--\r\n",
        200,
        "Content-Type: multipart/form-data; boundary=abc",
    );
    assert!(multipart.contains("book.bin") && multipart.contains("YQBi"));
    let boundary_like = exchange(
        addr,
        "POST",
        "/upload",
        "--abc\r\nContent-Disposition: form-data; name=\"file\"; filename=\"part.bin\"\r\n\r\na\r\n--abcXb\r\n--abc--\r\n",
        200,
        "Content-Type: multipart/form-data; boundary=abc",
    );
    assert!(
        boundary_like.contains("YQ0KLS1hYmNYYg=="),
        "{boundary_like}"
    );
    let mixed = exchange(
        addr,
        "POST",
        "/v1/mixed",
        "--abc\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\nNote\r\n--abc\r\nContent-Disposition: form-data; name=\"attachment\"; filename=\"note.bin\"\r\nContent-Type: application/octet-stream\r\n\r\na\0b\r\n--abc--\r\n",
        200,
        "Content-Type: multipart/form-data; boundary=abc",
    );
    assert!(
        mixed.contains("\"title\":\"Note\"") && mixed.contains("\"base64\":\"YQBi\""),
        "{mixed}"
    );
    exchange(
        addr,
        "POST",
        "/v1/mixed",
        "--abc\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\nNote\r\n--abc--\r\n",
        422,
        "Content-Type: multipart/form-data; boundary=abc",
    );
    let oversized = format!(
        "--abc\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\nNote\r\n--abc\r\nContent-Disposition: form-data; name=\"attachment\"; filename=\"large.bin\"\r\n\r\n{}\r\n--abc--\r\n",
        "x".repeat(33)
    );
    exchange(
        addr,
        "POST",
        "/v1/mixed",
        &oversized,
        413,
        "Content-Type: multipart/form-data; boundary=abc",
    );
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    write!(
        stream,
        "GET /chunks HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).unwrap();
    assert!(
        raw.contains("x-catalog: active") && raw.contains("5\r\nfirst\r\n6\r\nsecond\r\n0\r\n"),
        "{raw}"
    );
    let mut binary = TcpStream::connect(addr).unwrap();
    binary
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    binary
        .write_all(b"GET /binary HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut response = Vec::new();
    binary.read_to_end(&mut response).unwrap();
    assert!(
        response
            .windows(b"3\r\na\0b\r\n0\r\n".len())
            .any(|bytes| bytes == b"3\r\na\0b\r\n0\r\n")
    );
    let mut client = TcpStream::connect(addr).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    write!(client, "GET /long HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
    client.read_exact(&mut [0; 256]).unwrap();
    drop(client);
    let valid = r#"{"title":"Desk","quantity":3}"#;
    assert!(request(addr, "POST", "/v1/items", valid, 201).contains(r#""category":"home""#));
    request(addr, "POST", "/v1/items", &"x".repeat(1025), 413);
    for body in [
        r#"{"title":"a","quantity":2}"#,
        r#"{"title":"Book","quantity":-1}"#,
        r#"{"title":"Desk","quantity":2,"category":"invalid"}"#,
    ] {
        request(addr, "POST", "/v1/items", body, 422);
    }
    exchange(
        addr,
        "POST",
        "/v1/form",
        "title=Test&quantity=3",
        200,
        "Content-Type: application/x-www-form-urlencoded",
    );
    exchange(
        addr,
        "POST",
        "/v1/form",
        "--abc\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\nBook\r\n--abc\r\nContent-Disposition: form-data; name=\"quantity\"\r\n\r\n2\r\n--abc--\r\n",
        200,
        "Content-Type: multipart/form-data; boundary=abc",
    );
    let doc: serde_json::Value =
        serde_json::from_str(&request(addr, "GET", "/openapi.json", "", 200)).unwrap();
    assert_eq!(
        doc["paths"]["/v1/search"]["get"]["parameters"][0]["schema"]["default"],
        1
    );
    assert_eq!(
        doc["paths"]["/v1/items"]["post"]["responses"]["201"]["content"]["application/json"]["schema"]
            ["properties"]["title"]["minLength"],
        2
    );
    #[cfg(unix)]
    {
        assert!(
            Command::new("kill")
                .arg("-INT")
                .arg(server.0.id().to_string())
                .status()
                .unwrap()
                .success()
        );
        assert!(server.0.wait().unwrap().success());
        let mut events = String::new();
        server
            .0
            .stdout
            .take()
            .unwrap()
            .read_to_string(&mut events)
            .unwrap();
        assert!(
            events.starts_with("open\nstart\nrequest\nafter\nrelease catalog!\nrelease catalog\n"),
            "{events}"
        );
        assert_eq!(events.lines().filter(|s| *s == "request").count(), 2);
        for event in ["stream complete", "stream cancelled"] {
            assert_eq!(
                events.lines().filter(|s| *s == event).count(),
                1,
                "{events}"
            );
        }
        assert!(events.ends_with("stop\nrelease catalog\n"), "{events}");
    }
    let bad = tmp.path().join("bad.exe");
    fs::write(
        &src,
        source.replace(
            "\"application\", empty list",
            "\"application\", (list of (\"sha\" + \"red\"))",
        ),
    )
    .unwrap();
    build(&bad);
    let rejection = Command::new(bad).output().unwrap();
    assert!(!rejection.status.success());
    assert!(String::from_utf8_lossy(&rejection.stderr).contains("circular dependency"));
    assert!(rejection.stdout.is_empty());
}

fn bench(addr: &str, method: &str, path: &str, body: &str, clients: usize) {
    let mut times = std::thread::scope(|scope| {
        let workers = (0..clients)
            .map(|_| {
                scope.spawn(|| {
                    (0..1000 / clients)
                        .map(|_| {
                            let start = std::time::Instant::now();
                            request(addr, method, path, body, 200);
                            start.elapsed()
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect::<Vec<_>>();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap())
            .collect::<Vec<_>>()
    });
    times.sort();
    eprintln!(
        "{method} {path} fresh TCP clients={clients} n=1000 median={:?} p95={:?} p99={:?}",
        times[499], times[949], times[989]
    );
}

#[test]
#[ignore = "requires SwiftAPI runtime and native linker"]
fn independent_listeners() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("listeners.z");
    fs::write(
        &src,
        include_str!("../examples/swiftapi/listeners.z")
            .replace("8001", "0")
            .replace("8000", "0"),
    )
    .unwrap();
    let exe = tmp.path().join("listeners.exe");
    assert!(
        Command::new(env!("CARGO_BIN_EXE_hydrogen"))
            .arg("build")
            .arg(&src)
            .arg("-o")
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    let mut server = Server(
        Command::new(exe)
            .env("HYDROGEN_SWIFT_CONTROL", tmp.path())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut lines = BufReader::new(server.0.stderr.take().unwrap()).lines();
    let mut addresses = vec![];
    for (body, title) in [("first", "Public"), ("second", "Private")] {
        let line = lines.next().unwrap().unwrap();
        let addr = line
            .strip_prefix("SwiftAPI listening on http://")
            .expect(&line);
        assert_eq!(request(addr, "GET", "/", "", 200), body);
        let doc: serde_json::Value =
            serde_json::from_str(&request(addr, "GET", "/openapi.json", "", 200)).unwrap();
        assert_eq!(doc["info"]["title"], title);
        addresses.push(addr.to_owned());
    }
    fs::write(tmp.path().join("stop"), "").unwrap();
    assert!(server.0.wait().unwrap().success());
    for addr in addresses {
        assert!(TcpStream::connect(addr).is_err())
    }
}

#[test]
#[ignore = "requires SwiftAPI runtime and native linker"]
fn startup_failure_rolls_back() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("failure.z");
    fs::write(
        &source,
        r#"Use "std:SwiftAPI" as web.
Function acquire using context.
    Print "acquired".
    Return "resource".
End function.
Function release using resource.
    Print "released".
End function.
Function failStart using context.
    Return new Failure from web with "startup denied".
End function.
Function home using request.
    Return "should never serve".
End function.
Let dependency be new Service from web with "resource", "application", empty list, (call callback from web with acquire), (call callback from web with release).
Let hooks be new Lifecycle from web with (call callback from web with failStart), nothing.
Let route be call route from web with "GET", "/", home.
Call serve from web with (list of dependency, hooks, route), 0.
"#,
    )
    .unwrap();
    let exe = tmp.path().join("failure.exe");
    assert!(
        Command::new(env!("CARGO_BIN_EXE_hydrogen"))
            .args(["build"])
            .arg(&source)
            .arg("-o")
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    let outcome = Command::new(exe).output().unwrap();
    assert!(!outcome.status.success());
    assert_eq!(outcome.stdout, b"acquired\nreleased\n");
    let diagnostic = String::from_utf8_lossy(&outcome.stderr);
    assert!(diagnostic.contains("startup denied"), "{diagnostic}");
    assert!(!diagnostic.contains("SwiftAPI listening"), "{diagnostic}");
}

#[test]
#[ignore = "requires SwiftAPI runtime and native linker"]
fn request_dependency_failure_returns_503() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("request_failure.z");
    fs::write(
        &source,
        r#"Use "std:SwiftAPI" as web.
Function reject using context.
    Return new Failure from web with "database unavailable".
End function.
Function home using request.
    Return "should never run".
End function.
Let dependency be new Service from web with "database", "request", empty list, (call callback from web with reject), nothing.
Let route be call route from web with "GET", "/", home.
Let guarded be new With from web with route, (list of "database").
Call serve from web with (list of dependency, guarded), 0.
"#,
    )
    .unwrap();
    let exe = tmp.path().join("request_failure.exe");
    assert!(
        Command::new(env!("CARGO_BIN_EXE_hydrogen"))
            .args(["build"])
            .arg(&source)
            .arg("-o")
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    let mut child = Server(Command::new(exe).stderr(Stdio::piped()).spawn().unwrap());
    let mut reader = BufReader::new(child.0.stderr.take().unwrap());
    let mut startup = String::new();
    reader.read_line(&mut startup).unwrap();
    let addr = startup
        .trim()
        .strip_prefix("SwiftAPI listening on http://")
        .expect(&startup);
    assert_eq!(request(addr, "GET", "/", "", 503), "");
    assert_eq!(request(addr, "GET", "/", "", 503), "");
}

#[test]
#[ignore = "requires SwiftAPI runtime and native linker"]
fn secondary_startup_failure_stops_primary() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("cluster_failure.z");
    fs::write(
        &source,
        r#"Use "std:SwiftAPI" as web.
Function acquire using context.
    Print "primary acquired".
    Return "resource".
End function.
Function release using resource.
    Print "primary released".
End function.
Function reject using context.
    Return new Failure from web with "secondary denied".
End function.
Function home using request.
    Return "home".
End function.
Let dependency be new Service from web with "resource", "application", empty list, (call callback from web with acquire), (call callback from web with release).
Let firstRoute be call route from web with "GET", "/", home.
Let primary be new Application from web with "Primary", "1", "Primary", (list of dependency, firstRoute).
Let hook be new Lifecycle from web with (call callback from web with reject), nothing.
Let secondary be new Application from web with "Secondary", "1", "Secondary", (list of hook).
Let listener be new Listener from web with secondary, 0, nothing.
Let cluster be new Cluster from web with primary, (list of listener).
Call serve from web with cluster, 0, nothing.
"#,
    )
    .unwrap();
    let exe = tmp.path().join("cluster_failure.exe");
    assert!(
        Command::new(env!("CARGO_BIN_EXE_hydrogen"))
            .arg("build")
            .arg(&source)
            .arg("-o")
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    let outcome = Command::new(exe).output().unwrap();
    assert!(!outcome.status.success());
    assert_eq!(outcome.stdout, b"primary acquired\nprimary released\n");
    let diagnostic = String::from_utf8_lossy(&outcome.stderr);
    assert!(diagnostic.contains("secondary denied"), "{diagnostic}");
    assert!(!diagnostic.contains("SwiftAPI listening"), "{diagnostic}");
}

#[test]
#[ignore = "requires SwiftAPI runtime and native linker"]
fn incoming_stream_processes_before_body_completes() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("stream.z");
    fs::write(
        &src,
        include_str!("../examples/swiftapi/incoming_stream.z").replace("8000.", "0."),
    )
    .unwrap();
    let exe = tmp.path().join("stream.exe");
    assert!(
        Command::new(env!("CARGO_BIN_EXE_hydrogen"))
            .arg("build")
            .arg(&src)
            .arg("-o")
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    let mut server = Server(
        Command::new(exe)
            .stderr(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut ready = String::new();
    BufReader::new(server.0.stderr.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    let addr = ready
        .trim()
        .strip_prefix("SwiftAPI listening on http://")
        .expect(&ready);
    let output = server.0.stdout.take().unwrap();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut lines = BufReader::new(output).lines();
        while let Some(Ok(line)) = lines.next() {
            if send.send(line).is_err() {
                break;
            }
        }
    });
    let mut connection = TcpStream::connect(addr).unwrap();
    connection
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    connection.write_all(b"POST /sum HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/octet-stream\r\nContent-Length: 9\r\n\r\n\x00\xff\x01").unwrap();
    assert_eq!(
        receive.recv_timeout(Duration::from_secs(3)).unwrap(),
        "received chunk"
    );
    connection.write_all(b"\x02\x03\x04\x05\x06\x07").unwrap();
    let mut response = String::new();
    connection.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 200 "), "{response}");
    assert!(response.ends_with("[9,283]"), "{response}");
    assert_eq!(request(addr, "POST", "/sum", "", 200), "[0,0]");
    let mut chunked = TcpStream::connect(addr).unwrap();
    chunked
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    chunked.write_all(b"POST /sum HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nTransfer-Encoding: chunked\r\nContent-Type: application/octet-stream\r\n\r\n3\r\n\x00\xff\x01\r\n2\r\n\x02\x03\r\n0\r\n\r\n").unwrap();
    let mut chunked_response = String::new();
    chunked.read_to_string(&mut chunked_response).unwrap();
    assert!(
        chunked_response.starts_with("HTTP/1.1 200 "),
        "{chunked_response}"
    );
    assert!(chunked_response.ends_with("[5,261]"), "{chunked_response}");
    let mut large = TcpStream::connect(addr).unwrap();
    large
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    large.write_all(b"POST /sum HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Length: 1048577\r\n\r\n").unwrap();
    let mut rejected = String::new();
    large.read_to_string(&mut rejected).unwrap();
    assert!(rejected.starts_with("HTTP/1.1 413 "), "{rejected}");
    let longer = "a".repeat(257);
    assert_eq!(request(addr, "POST", "/sum", &longer, 200), "[257,24929]");
    let mut broken = TcpStream::connect(addr).unwrap();
    broken
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    broken.write_all(b"POST /sum HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/octet-stream\r\nContent-Length: 100\r\n\r\nabc").unwrap();
    broken.shutdown(std::net::Shutdown::Write).unwrap();
    loop {
        if receive.recv_timeout(Duration::from_secs(3)).unwrap() == "stream error" {
            break;
        }
    }
    assert_eq!(request(addr, "POST", "/sum", "abc", 200), "[3,294]");
}

#[test]
#[ignore = "requires SQLite runtime and native linker"]
fn relational_storage() {
    let tmp = tempfile::tempdir().unwrap();
    let exe = tmp.path().join("relations.exe");
    let src = tmp.path().join("relations.z");
    let mut source = include_str!("../examples/swiftapi/relations.z").to_owned();
    if std::env::var_os("HYDROGEN_TEST_POSTGRES").is_some() {
        let suffix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        for name in ["projects", "tasks"] {
            let table = format!("{name}_{suffix}");
            source = source
                .replace(&format!("\"{name}\""), &format!("\"{table}\""))
                .replace(&format!("\"{name}."), &format!("\"{table}."))
                .replace(
                    &format!("\"board.db\", (new Table from web with \"{table}\""),
                    &format!("\"postgres:{table}\", (new Table from web with \"{table}\""),
                );
        }
    }
    fs::write(&src, source).unwrap();
    assert!(
        Command::new(env!("CARGO_BIN_EXE_hydrogen"))
            .arg("build")
            .arg(&src)
            .arg("-o")
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    let mut task_id = 1;
    for first in [true, false] {
        let mut server = Server(
            Command::new(&exe)
                .current_dir(tmp.path())
                .env("HYDROGEN_SWIFT_PORT", "0")
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let banner = BufReader::new(server.0.stderr.take().unwrap())
            .lines()
            .next()
            .unwrap()
            .unwrap();
        let addr = banner
            .strip_prefix("SwiftAPI listening on http://")
            .expect(&banner);
        if first {
            let task = r#"{"projectId":1,"title":"O'Brien"}"#;
            request(addr, "POST", "/tasks", task, 409);
            request(addr, "POST", "/projects", r#"{"title":"Release"}"#, 201);
            request(addr, "POST", "/projects", r#"{"title":"Empty"}"#, 201);
            let created: serde_json::Value =
                serde_json::from_str(&request(addr, "POST", "/tasks", task, 201)).unwrap();
            task_id = created["id"].as_u64().unwrap() as usize;
            if std::env::var_os("HYDROGEN_TEST_POSTGRES").is_none() {
                assert_eq!(task_id, 1);
            }
        }
        let rows: serde_json::Value =
            serde_json::from_str(&request(addr, "GET", "/tasks", "", 200)).unwrap();
        assert_eq!(
            rows,
            serde_json::json!([{"id":task_id,"value":{"projectId":1,"title":"O'Brien","done":false}}])
        );
        request(addr, "DELETE", "/projects/1", "", 409);
        let children: serde_json::Value =
            serde_json::from_str(&request(addr, "GET", "/projects/tasks", "", 200)).unwrap();
        assert_eq!(
            children,
            serde_json::json!([{"title":"Release","child_title":"O'Brien"},{"title":"Empty","child_title":null}])
        );
        let joined: serde_json::Value =
            serde_json::from_str(&request(addr, "GET", "/tasks/by-title/O%27Brien", "", 200))
                .unwrap();
        assert_eq!(
            joined,
            serde_json::json!([{"id":task_id,"title":"O'Brien","parent_title":"Release"}])
        );
        assert_eq!(
            request(addr, "GET", "/tasks/by-title/%27%20OR%201%3D1", "", 200),
            "[]"
        );
        if !first {
            std::thread::scope(|scope| {
                for index in 0..8 {
                    scope.spawn(move || {
                        let body = format!(r#"{{"projectId":1,"title":"Task {index}"}}"#);
                        request(addr, "POST", "/tasks", &body, 201);
                    });
                }
            });
            let rows: serde_json::Value =
                serde_json::from_str(&request(addr, "GET", "/tasks", "", 200)).unwrap();
            let tasks = rows.as_array().unwrap();
            assert_eq!(tasks.len(), 9);
            let peers: serde_json::Value = serde_json::from_str(&request(
                addr,
                "GET",
                &format!("/tasks/{task_id}/siblings"),
                "",
                200,
            ))
            .unwrap();
            assert_eq!(peers.as_array().unwrap().len(), 9);
            for (index, row) in peers.as_array().unwrap().iter().enumerate() {
                assert_eq!(row["parent_title"], "Release");
                assert_eq!(row["parent_child_id"], tasks[index]["id"]);
            }
            for (index, task) in tasks.iter().enumerate() {
                assert_eq!(task["id"], index + task_id);
            }
        }
    }
}

#[test]
#[ignore = "requires SwiftAPI runtime and native linker"]
fn concurrent_streams_are_bounded_and_shutdown_releases_readers() {
    let tmp = tempfile::tempdir().unwrap();
    let exe = tmp.path().join("concurrent.exe");
    assert!(
        Command::new(env!("CARGO_BIN_EXE_hydrogen"))
            .args(["build", "examples/swiftapi/concurrent_streams.z", "-o"])
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    let mut server = Server(
        Command::new(exe)
            .env("HYDROGEN_SWIFT_CONTROL", tmp.path())
            .env("HYDROGEN_SWIFT_DRAIN_SECONDS", "2")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut ready = String::new();
    BufReader::new(server.0.stderr.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    let addr = ready
        .trim()
        .strip_prefix("SwiftAPI listening on http://")
        .expect(&ready);
    let (send, receive) = std::sync::mpsc::channel();
    let output = server.0.stdout.take().unwrap();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if send.send(line).is_err() {
                break;
            }
        }
    });
    let event = || receive.recv_timeout(Duration::from_secs(3)).unwrap();
    let pause = || {
        let mut conn = TcpStream::connect(addr).unwrap();
        conn.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        conn.write_all(b"POST /upload HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Length: 2\r\n\r\na").unwrap();
        assert_eq!(event(), "paused");
        conn
    };
    for (frame, error) in [
        ("1\r\na\r\nG\r\n", "malformed request framing"),
        ("1\r\na\r\n400\r\n", "request stream size limit exceeded"),
    ] {
        let mut conn = TcpStream::connect(addr).unwrap();
        conn.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        write!(conn, "POST /upload HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nTransfer-Encoding: chunked\r\n\r\n{frame}").unwrap();
        assert_eq!(event(), "paused");
        if error.contains("size") {
            conn.write_all(&[0; 1024]).unwrap();
        }
        assert_eq!(event(), error);
    }
    #[cfg(target_os = "linux")]
    let sample = |stage: &str| {
        let status = fs::read_to_string(format!("/proc/{}/status", server.0.id())).unwrap();
        let metrics = status
            .lines()
            .filter(|line| {
                ["VmRSS:", "VmHWM:", "Threads:"]
                    .iter()
                    .any(|key| line.starts_with(key))
            })
            .collect::<Vec<_>>();
        eprintln!("{stage} {metrics:?}");
    };
    #[cfg(target_os = "linux")]
    sample("idle");
    let mut clients = [pause(), pause(), pause()];
    assert_eq!(request(addr, "GET", "/ready", "", 200), "ready");
    request(addr, "POST", "/upload", "ab", 503);
    #[cfg(target_os = "linux")]
    sample("three paused");
    let started = std::time::Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                for _ in 0..16 {
                    assert_eq!(request(addr, "GET", "/ready", "", 200), "ready");
                }
            });
        }
    });
    eprintln!(
        "128 requests across eight clients in {:?}",
        started.elapsed()
    );
    #[cfg(target_os = "linux")]
    sample("after load");
    clients[0].write_all(b"b").unwrap();
    let mut response = String::new();
    clients[0].read_to_string(&mut response).unwrap();
    assert!(response.ends_with("received"), "{response}");
    clients[0] = pause();
    fs::write(tmp.path().join("stop"), "").unwrap();
    for _ in 0..3 {
        assert_eq!(event(), "request stream shutting down");
    }
    assert_eq!(event(), "released");
    assert!(server.0.wait().unwrap().success());
}

#[test]
#[ignore = "requires SwiftAPI runtime and native linker"]
fn multipart_network_fragmentation_and_binary_uploads() {
    let tmp = tempfile::tempdir().unwrap();
    // Keep compiler outputs (including the Windows runtime DLL) separate from
    // the request working directory. The nested directory keeps the traversal
    // filename in this test inside the temporary sandbox if mishandled.
    let build_dir = tmp.path().join("build");
    let work_parent = tmp.path().join("work");
    let work_dir = work_parent.join("requests");
    fs::create_dir(&build_dir).unwrap();
    fs::create_dir_all(&work_dir).unwrap();
    let exe = build_dir.join("multipart.exe");
    assert!(
        Command::new(env!("CARGO_BIN_EXE_hydrogen"))
            .args(["build", "examples/swiftapi/multipart.z", "-o"])
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    let mut server = Server(
        Command::new(exe)
            .current_dir(&work_dir)
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut banner = String::new();
    BufReader::new(server.0.stderr.take().unwrap())
        .read_line(&mut banner)
        .unwrap();
    let addr = banner
        .trim()
        .strip_prefix("SwiftAPI listening on http://")
        .expect(&banner);
    let headers = "Content-Type: multipart/form-data; boundary=abc";
    let prefix = "--abc\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\nTest\r\n--abc\r\nContent-Disposition: form-data; name=\"note\"\r\n\r\n\r\n--abc\r\nContent-Disposition: form-data; name=\"attachment\"; filename=\"../../ignored.bin\"\r\n\r\n";
    let end = "\r\n--abc--\r\n";
    let send = |bytes: &[u8], fragment: usize| {
        let mut conn = TcpStream::connect(addr).unwrap();
        conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(conn, "POST /submit HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n{headers}\r\nContent-Length: {}\r\n\r\n", prefix.len()+bytes.len()+end.len()).unwrap();
        for part in [prefix.as_bytes(), bytes, end.as_bytes()] {
            for piece in part.chunks(fragment) {
                conn.write_all(piece).unwrap();
            }
        }
        let mut result = String::new();
        conn.read_to_string(&mut result).unwrap();
        assert!(result.starts_with("HTTP/1.1 200 "), "{result}");
        let value: serde_json::Value =
            serde_json::from_str(result.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(value[0], "Test");
        assert_eq!(value[1], "");
        assert_eq!(value[2], bytes.len());
        value[3].as_str().unwrap().to_owned()
    };
    assert_eq!(send(b"\0\xff\x01", 1), "AP8B");
    assert_eq!(send(b"", 1), "");
    let data = b"\0\xff\x01".repeat(65536);
    std::thread::scope(|scope| {
        for size in [1024, 8192, 16384] {
            let data = &data;
            scope.spawn(move || assert_eq!(send(data, size), "AP8B".repeat(65536)));
        }
    });
    exchange(
        addr,
        "POST",
        "/submit",
        &format!("{prefix}{}{end}", "a".repeat(262145)),
        413,
        headers,
    );
    exchange(addr, "POST", "/submit", prefix, 400, headers);
    exchange(
        addr,
        "POST",
        "/submit",
        "--abc\r\ninvalid header\r\n\r\n",
        400,
        headers,
    );
    let mut interrupted = TcpStream::connect(addr).unwrap();
    write!(interrupted, "POST /submit HTTP/1.1\r\nHost: localhost\r\n{headers}\r\nContent-Length: 30000\r\n\r\n{prefix}").unwrap();
    drop(interrupted);
    assert_eq!(send(b"abc", 1), "YWJj");
    assert_eq!(fs::read_dir(&work_dir).unwrap().count(), 0);
    assert_eq!(fs::read_dir(&work_parent).unwrap().count(), 1);
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 2);
}

#[test]
#[ignore = "requires SwiftAPI runtime and native linker"]
fn transient_budget_rolls_back_before_route_dispatch() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("budget.z");
    let exe = tmp.path().join("budget.exe");
    let mut program = String::from(
        r#"Use "std:SwiftAPI" as web.
Function factory using context.
    Print "acquired".
    Return "resource".
End function.
Function release using resource.
    Print "released".
End function.
Function handler using request.
    Print "handler".
    Return "ok".
End function.
Let build be call callback from web with factory.
Let cleanup be call callback from web with release.
"#,
    );
    let mut names = Vec::new();
    for index in 0..12 {
        let deps = if index == 0 {
            "empty list".into()
        } else {
            format!("(list of \"s{}\", \"s{}\")", index - 1, index - 1)
        };
        program.push_str(&format!("Let service{index} be new Service from web with \"s{index}\", \"transient\", {deps}, build, cleanup.\n"));
        names.push(format!("service{index}"));
    }
    program.push_str(&format!(
        r#"Let route be call route from web with "GET", "/work", handler.
Let work be new With from web with route, (list of "s11").
Call serve from web with (list of {}, work), 0."#,
        names.join(", ")
    ));
    fs::write(&source, program).unwrap();
    assert!(
        Command::new(env!("CARGO_BIN_EXE_hydrogen"))
            .arg("build")
            .arg(source)
            .arg("-o")
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    let log = tmp.path().join("events");
    let mut server = Server(
        Command::new(exe)
            .env("HYDROGEN_SWIFT_CONTROL", tmp.path())
            .stdout(fs::File::create(&log).unwrap())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut banner = String::new();
    let mut errors = BufReader::new(server.0.stderr.take().unwrap());
    errors.read_line(&mut banner).unwrap();
    let addr = banner
        .trim()
        .strip_prefix("SwiftAPI listening on http://")
        .expect(&banner);
    request(addr, "GET", "/work", "", 503);
    fs::write(tmp.path().join("stop"), "").unwrap();
    assert!(server.0.wait().unwrap().success());
    let output = fs::read_to_string(log).unwrap();
    let acquired = output.lines().filter(|line| *line == "acquired").count();
    let released = output.lines().filter(|line| *line == "released").count();
    assert!(acquired > 0 && acquired <= 1024);
    assert_eq!(released, acquired);
    assert_eq!(output.lines().count(), acquired + released);
}

fn postgres_query() {
    let tmp = tempfile::tempdir().unwrap();
    let exe = tmp.path().join("offers.exe");
    let src = tmp.path().join("offers.z");
    let collection = format!(
        "postgres:offers_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    fs::write(
        &src,
        include_str!("../examples/swiftapi/postgres_query.z")
            .replace("postgres:offers", &collection),
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO_BIN_EXE_hydrogen"))
            .arg("build")
            .arg(&src)
            .arg("-o")
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    let mut server = Server(
        Command::new(exe)
            .current_dir(tmp.path())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut banner = String::new();
    let mut errors = BufReader::new(server.0.stderr.take().unwrap());
    errors.read_line(&mut banner).unwrap();
    let addr = banner
        .trim()
        .strip_prefix("SwiftAPI listening on http://")
        .expect(&banner);
    for (stock, active) in [(1, true), (3, true), (2, true), (4, false), (0, true)] {
        let body = serde_json::json!({"title":"O'Brien","stock":stock,"active":active});
        request(addr, "POST", "/offers", &body.to_string(), 201);
    }
    std::thread::scope(|scope| {
        for client in 0..8 {
            scope.spawn(move || {
                for index in 0..10 {
                    let title = format!("item{client}_{index}");
                    let body = serde_json::json!({"title":title,"stock":1,"active":true});
                    let posted = request(addr, "POST", "/offers", &body.to_string(), 201);
                    let entry: serde_json::Value = serde_json::from_str(&posted).unwrap();
                    assert_eq!(entry["value"]["title"], title);
                    let rows = request(addr, "GET", &format!("/offers/{title}"), "", 200);
                    let rows: serde_json::Value = serde_json::from_str(&rows).unwrap();
                    assert_eq!(rows[0]["title"], title);
                }
            });
        }
    });
    let result: serde_json::Value =
        serde_json::from_str(&request(addr, "GET", "/offers/O%27Brien", "", 200)).unwrap();
    assert_eq!(
        result,
        serde_json::json!([
            {"title":"O'Brien","stock":3,"active":true,"category":null},
            {"title":"O'Brien","stock":2,"active":true,"category":null}
        ])
    );
    assert_eq!(
        request(addr, "GET", "/offers/%27%20OR%201%3D1", "", 200),
        "[]"
    );
}

#[test]
#[ignore = "requires SwiftAPI runtime and native linker"]
fn request_deadline_cancels_input_and_releases_admission() {
    let tmp = tempfile::tempdir().unwrap();
    let exe = tmp.path().join("deadline.exe");
    assert!(
        Command::new(env!("CARGO_BIN_EXE_hydrogen"))
            .args(["build", "examples/swiftapi/concurrent_streams.z", "-o"])
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    let mut server = Server(
        Command::new(exe)
            .env("HYDROGEN_SWIFT_REQUEST_SECONDS", "1")
            .env("HYDROGEN_SWIFT_CONTROL", tmp.path())
            .stderr(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut banner = String::new();
    let mut errors = BufReader::new(server.0.stderr.take().unwrap());
    errors.read_line(&mut banner).unwrap();
    let addr = banner
        .trim()
        .strip_prefix("SwiftAPI listening on http://")
        .expect(&banner);
    let mut conn = TcpStream::connect(addr).unwrap();
    conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    conn.write_all(b"POST /upload HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Length: 2\r\n\r\na").unwrap();
    let mut response = String::new();
    conn.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 504 "), "{response}");
    assert_eq!(request(addr, "POST", "/upload", "ab", 200), "received");
    assert_eq!(request(addr, "GET", "/ready", "", 200), "ready");
    fs::write(tmp.path().join("stop"), "").unwrap();
    assert!(server.0.wait().unwrap().success());
    let mut output = String::new();
    server
        .0
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut output)
        .unwrap();
    assert!(
        output.contains("request processing deadline exceeded"),
        "{output}"
    );
    assert!(output.ends_with("released\n"), "{output}");
}

#[test]
#[ignore = "requires SwiftAPI runtime and native linker"]
fn admission_saturation_disconnect_and_buffered_shutdown() {
    let tmp = tempfile::tempdir().unwrap();
    let exe = tmp.path().join("catalog.exe");
    assert!(
        Command::new(env!("CARGO_BIN_EXE_hydrogen"))
            .args(["build", "examples/swiftapi/catalog.z", "-o"])
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    let mut server = Server(
        Command::new(exe)
            .env("HYDROGEN_SWIFT_CONTROL", tmp.path())
            .env("HYDROGEN_SWIFT_PORT", "0")
            .env("HYDROGEN_SWIFT_DRAIN_SECONDS", "2")
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut banner = String::new();
    let mut errors = BufReader::new(server.0.stderr.take().unwrap());
    errors.read_line(&mut banner).unwrap();
    let addr = banner
        .trim()
        .strip_prefix("SwiftAPI listening on http://")
        .expect(&banner);
    let mut clients = Vec::new();
    for _ in 0..32 {
        let mut conn = TcpStream::connect(addr).unwrap();
        conn.write_all(b"POST /items HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: 128\r\n\r\n{").unwrap();
        clients.push(conn);
    }
    let wait_for = |status: &str| {
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        loop {
            let mut conn = TcpStream::connect(addr).unwrap();
            conn.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            conn.write_all(
                b"GET /items/42 HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
            )
            .unwrap();
            let mut reply = String::new();
            conn.read_to_string(&mut reply).unwrap();
            if reply.starts_with(status) {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "{reply}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    wait_for("HTTP/1.1 503 ");
    clients.truncate(16);
    wait_for("HTTP/1.1 200 ");
    fs::write(tmp.path().join("stop"), "").unwrap();
    assert!(server.0.wait().unwrap().success());
    let mut log = String::new();
    errors.read_to_string(&mut log).unwrap();
    assert!(!log.contains("network drain deadline reached"), "{log}");
}

#[test]
#[ignore = "requires SQLite runtime and native linker"]
fn named_table_migration_is_transactional_and_idempotent() {
    let tmp = tempfile::tempdir().unwrap();
    let run = |name: &str, source: &str| {
        let file = tmp.path().join(format!("{name}.z"));
        let exe = tmp.path().join(format!("{name}.exe"));
        fs::write(&file, source).unwrap();
        assert!(
            Command::new(env!("CARGO_BIN_EXE_hydrogen"))
                .arg("build")
                .arg(file)
                .arg("-o")
                .arg(&exe)
                .status()
                .unwrap()
                .success()
        );
        Command::new(exe).current_dir(tmp.path()).output().unwrap()
    };
    let init = r#"Use "std:SwiftAPI" as web.
Structure OldTask with title.
Let model be new Table from web with "tasks", (new OldTask with ""), empty list.
Let store be call openStore from web with "tasks.db", model.
Call insert from web with store, (new OldTask with "First").
Call insert from web with store, (new OldTask with "Second").
"#;
    let postgres = std::env::var_os("HYDROGEN_TEST_POSTGRES").is_some();
    let path = if postgres {
        format!("postgres:tasks_{}", std::process::id())
    } else {
        "tasks.db".to_owned()
    };
    let source = |text: &str| {
        text.replace("tasks.db", &path).replace(
            "\"tasks\"",
            &format!("\"{}\"", path.strip_prefix("postgres:").unwrap_or("tasks")),
        )
    };
    let init = source(init);
    assert!(run("initialize", &init).status.success());
    let migration = source(include_str!("../examples/swiftapi/table_migration.z"));
    let broken = migration.replace("    Return new Task", "    If field title of prior is equal to \"Second\".\n        Return nothing.\n    End if.\n    Return new Task");
    let failed = run("invalid", &broken);
    assert!(!failed.status.success());
    assert!(
        String::from_utf8_lossy(&failed.stderr).contains("invalid migrated row"),
        "{}",
        String::from_utf8_lossy(&failed.stderr)
    );
    let rollback = run("rollback", init.split("Call insert").next().unwrap());
    assert!(
        rollback.status.success(),
        "{}",
        String::from_utf8_lossy(&rollback.stderr)
    );
    let wrong = migration.replace("with 2, old", "with 3, old");
    assert!(!run("wrong", &wrong).status.success());
    let good = run("upgrade", &migration);
    assert!(
        good.status.success(),
        "{}",
        String::from_utf8_lossy(&good.stderr)
    );
    let output = String::from_utf8(good.stdout).unwrap();
    assert!(
        output.contains("First")
            && output.contains("Second")
            && output.matches("local").count() == 2,
        "{output}"
    );
    assert!(!run("wrong_replay", &wrong).status.success());
    let reopened = run("reopen", &broken);
    assert!(reopened.status.success());
    assert_eq!(String::from_utf8(reopened.stdout).unwrap(), output);
}

fn stream_server(tmp: &tempfile::TempDir, example: &str) -> (Server, String) {
    let exe = tmp.path().join("streams.exe");
    assert!(
        Command::new(env!("CARGO_BIN_EXE_hydrogen"))
            .args(["build", example, "-o"])
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    let mut server = Server(
        Command::new(exe)
            .env("HYDROGEN_SWIFT_CONTROL", tmp.path())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut ready = String::new();
    BufReader::new(server.0.stderr.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    let addr = ready
        .trim()
        .strip_prefix("SwiftAPI listening on http://")
        .expect(&ready)
        .to_owned();
    (server, addr)
}

fn binary_request(addr: &str, path: &str, body: &[u8]) -> serde_json::Value {
    let mut conn = TcpStream::connect(addr).unwrap();
    conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(conn,"POST {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n\r\n",body.len()).unwrap();
    conn.write_all(body).unwrap();
    let mut result = String::new();
    conn.read_to_string(&mut result).unwrap();
    assert!(result.starts_with("HTTP/1.1 200 "), "{result}");
    serde_json::from_str(result.split_once("\r\n\r\n").unwrap().1).expect(&result)
}

#[test]
#[ignore = "requires SwiftAPI runtime and native linker"]
fn strict_utf8_streams_preserve_scalars_and_latch_errors() {
    use serde_json::json;
    let tmp = tempfile::tempdir().unwrap();
    let (_server, addr) = stream_server(&tmp, "examples/swiftapi/text_stream.z");
    let text = "\u{feff}a\0é中😀";
    assert_eq!(
        binary_request(&addr, "/text", text.as_bytes()),
        json!([text, true])
    );
    assert_eq!(binary_request(&addr, "/text", b""), json!(["", true]));
    assert_eq!(
        binary_request(&addr, "/decode", text.as_bytes()),
        json!([true, text, text.len(), false, false])
    );
    for invalid in [&b"\xc0\x80"[..], b"\xed\xa0\x80", b"\xf0\x9f", b"\xff"] {
        assert_eq!(
            binary_request(&addr, "/text", invalid),
            json!(["invalid UTF-8", true])
        );
        let decoded = binary_request(&addr, "/decode", invalid);
        assert_eq!(decoded[0], false);
        assert_eq!(decoded[1], "invalid UTF-8");
        assert_eq!(decoded[2], invalid.len());
    }
}

#[test]
#[ignore = "requires SwiftAPI runtime and native linker"]
fn streaming_parts_are_incremental_bounded_and_cancelled_together() {
    use serde_json::json;
    let tmp = tempfile::tempdir().unwrap();
    let (mut server, addr) = stream_server(&tmp, "examples/swiftapi/stream_parts.z");
    let output = server.0.stdout.take().unwrap();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if send.send(line).is_err() {
                break;
            }
        }
    });
    let start = "--abc\r\nContent-Disposition: form-data; name=\"empty\"\r\n\r\n\r\n--abc\r\nContent-Disposition: form-data; name=\"file\"; filename=\"../file\"\r\nContent-Type: image/png\r\n\r\n";
    let end = "\r\n--abc--\r\n";
    let data = "ABC\0\r\n--abcX";
    let request_body = format!("{start}{data}{end}");
    let headers = "Content-Type: multipart/form-data; boundary=abc";
    let mut conn = TcpStream::connect(&addr).unwrap();
    conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(conn,"POST /upload HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n{headers}\r\nContent-Length: {}\r\n\r\n", request_body.len()).unwrap();
    for byte in start.bytes().chain(data.bytes()) {
        conn.write_all(&[byte]).unwrap();
    }
    assert_eq!(
        receive.recv_timeout(Duration::from_secs(3)).unwrap(),
        "started"
    );
    assert_eq!(request(&addr, "GET", "/health", "", 200), "ready");
    for byte in end.bytes() {
        conn.write_all(&[byte]).unwrap();
    }
    let mut raw = String::new();
    conn.read_to_string(&mut raw).unwrap();
    assert!(raw.starts_with("HTTP/1.1 200 "), "{raw}");
    let value: serde_json::Value =
        serde_json::from_str(raw.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(
        value,
        json!([
            ["empty", null, "application/octet-stream", 0, 0],
            [
                "file",
                "../file",
                "image/png",
                data.len(),
                data.bytes().map(usize::from).sum::<usize>()
            ]
        ])
    );
    let post = |path: &str, body: &str| -> serde_json::Value {
        serde_json::from_str(&exchange(&addr, "POST", path, body, 200, headers)).unwrap()
    };
    for path in ["/cancelPart", "/cancelBody"] {
        assert_eq!(
            post(path, &request_body),
            json!(["stream cancelled", true, true])
        );
    }
    assert_eq!(
        post("/upload", &format!("{start}{}{end}", "a".repeat(65))),
        json!(["multipart size limit exceeded", true, true])
    );
    assert_eq!(
        post("/upload", &format!("{start}abc")),
        json!(["malformed or incomplete multipart body", true, true])
    );
    assert_eq!(
        post("/upload", "--abc\r\nBad\r\n\r\n"),
        json!(["malformed or incomplete multipart body", true])
    );
    let spec: serde_json::Value =
        serde_json::from_str(&request(&addr, "GET", "/openapi.json", "", 200)).unwrap();
    assert_eq!(
        spec["paths"]["/upload"]["post"]["requestBody"]["content"]["multipart/form-data"]["schema"]
            ["x-partBytes"],
        64
    );
}

fn stream_events(server: &mut Server) -> std::sync::mpsc::Receiver<String> {
    let output = server.0.stdout.take().unwrap();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if send.send(line).is_err() {
                break;
            }
        }
    });
    receive
}

#[test]
#[ignore = "requires SwiftAPI runtime and native linker"]
fn async_input_suspends_and_resumes_without_occupying_workers() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut server, addr) = stream_server(&tmp, "examples/swiftapi/async_input.z");
    let receive = stream_events(&mut server);
    let event = || receive.recv_timeout(Duration::from_secs(5)).unwrap();
    let mut clients = Vec::new();
    for _ in 0..8 {
        let mut conn = TcpStream::connect(&addr).unwrap();
        conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        conn.write_all(b"POST /upload HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Length: 2\r\n\r\na").unwrap();
        clients.push(conn);
    }
    for _ in 0..8 {
        assert_eq!(event(), "paused");
    }
    assert_eq!(request(&addr, "GET", "/ready", "", 200), "ready");
    drop(clients.pop());
    assert_eq!(event(), "released");
    for mut conn in clients {
        conn.write_all(b"b").unwrap();
        let mut raw = String::new();
        conn.read_to_string(&mut raw).unwrap();
        assert!(raw.starts_with("HTTP/1.1 200 "), "{raw}");
        assert_eq!(raw.split_once("\r\n\r\n").unwrap().1, "2/3");
        assert_eq!(event(), "done");
        assert_eq!(event(), "released");
    }
    assert_eq!(request(&addr, "POST", "/upload", "a", 200), "early end");
    assert_eq!(event(), "paused");
    assert_eq!(event(), "released");

    // Race delivery of the awaited byte with connection cancellation.
    // The handler may complete first, but the request service must release once.
    for _ in 0..24 {
        let mut client = TcpStream::connect(&addr).unwrap();
        client.write_all(b"POST /upload HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Length: 2\r\n\r\na").unwrap();
        assert_eq!(event(), "paused");
        client.write_all(b"b").unwrap();
        drop(client);
        let mut result = event();
        if result == "done" {
            result = event();
        }
        assert_eq!(result, "released");
    }

    let mut paused = TcpStream::connect(&addr).unwrap();
    paused.write_all(b"POST /upload HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Length: 2\r\n\r\na").unwrap();
    assert_eq!(event(), "paused");
    fs::write(tmp.path().join("stop"), "").unwrap();
    assert_eq!(event(), "released");
    assert!(server.0.wait().unwrap().success());
    assert!(receive.try_recv().is_err());
}

#[test]
#[ignore = "requires SwiftAPI runtime and native linker"]
fn mixed_input_reserves_a_worker_for_unrelated_requests() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut server, addr) = stream_server(&tmp, "examples/swiftapi/mixed_input.z");
    let receive = stream_events(&mut server);
    let event = || receive.recv_timeout(Duration::from_secs(5)).unwrap();
    let mut clients = Vec::new();
    for _ in 0..4 {
        let mut conn = TcpStream::connect(&addr).unwrap();
        conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        conn.write_all(b"POST /upload HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Length: 2\r\n\r\na").unwrap();
        assert_eq!(event(), "waiting");
        clients.push(conn);
    }
    assert_eq!(request(&addr, "GET", "/ready", "", 200), "ready");
    let mut rejected = String::new();
    clients
        .pop()
        .unwrap()
        .read_to_string(&mut rejected)
        .unwrap();
    assert!(rejected.starts_with("HTTP/1.1 503 "), "{rejected}");
    assert!(
        rejected.ends_with("blocking stream capacity reached"),
        "{rejected}"
    );
    for mut conn in clients {
        conn.write_all(b"b").unwrap();
        let mut raw = String::new();
        conn.read_to_string(&mut raw).unwrap();
        assert!(raw.ends_with("received"), "{raw}");
    }
    assert_eq!(request(&addr, "POST", "/upload", "ab", 200), "received");
    fs::write(tmp.path().join("stop"), "").unwrap();
    assert!(server.0.wait().unwrap().success());
}
