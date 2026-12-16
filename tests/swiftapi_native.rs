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
    let mut conn = TcpStream::connect(addr).unwrap();
    conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(conn,"{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
    let mut result = String::new();
    conn.read_to_string(&mut result).unwrap();
    assert!(
        result.starts_with(&format!("HTTP/1.1 {status} ")),
        "{result}"
    );
    result.split_once("\r\n\r\n").unwrap().1.into()
}
#[test]
#[ignore = "requires SwiftAPI runtime and ZPP_LLC on Linux or ZPP_CLANG on Windows"]
fn native_http() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("main.z");
    let exe = tmp.path().join("app.exe");
    fs::write(
        &src,
        include_str!("../examples/swiftapi/catalog.z").replace("app, 8000.", "app, 0."),
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO_BIN_EXE_zpp-driver"))
            .arg("build")
            .arg(src)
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
    if std::env::var_os("ZPP_SWIFT_BENCH").is_some() {
        for path in ["/items/profile", "/items/42", "/openapi.json"] {
            let mut times = Vec::new();
            for _ in 0..1000 {
                let start = std::time::Instant::now();
                request(addr, "GET", path, "", 200);
                times.push(start.elapsed());
            }
            times.sort();
            eprintln!(
                "{path} fresh TCP n=1000 median={:?} p95={:?} p99={:?}",
                times[499], times[949], times[989]
            );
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
        include_str!("../examples/swiftapi/products.z").replace("app, 8000,", "app, 0,"),
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO_BIN_EXE_zpp-driver"))
            .arg("build")
            .arg(src)
            .arg("-o")
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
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
        } else {
            assert!(request(addr, "GET", "/products", "", 200).contains(item));
            assert!(request(addr, "GET", "/products/1", "", 200).contains(item));
            let replacement = r#"{"name":"Lamp","quantity":1}"#;
            assert!(request(addr, "PUT", "/products/1", replacement, 200).contains(replacement));
            assert!(request(addr, "GET", "/products/1", "", 200).contains(replacement));
            request(addr, "DELETE", "/products/1", "", 204);
            request(addr, "GET", "/products/1", "", 404);
            assert_eq!(request(addr, "GET", "/products", "", 200), "[]");
        }
    }
}
