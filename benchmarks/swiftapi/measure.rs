//! Build with rustc -O. One fresh TCP connection per operation.
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    sync::Barrier,
    time::{Duration, Instant},
};

fn request(addr: SocketAddr) {
    let mut conn = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).unwrap();
    conn.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    conn.write_all(b"GET /items/42 HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut raw = String::new();
    conn.read_to_string(&mut raw).unwrap();
    assert!(raw.starts_with("HTTP/1.1 200 "));
    assert_eq!(
        raw.split_once("\r\n\r\n").unwrap().1,
        r#"{"id":42,"title":"Item 42"}"#
    );
}
fn main() {
    let addr: SocketAddr = std::env::args().nth(1).unwrap().parse().unwrap();
    assert!(addr.ip().is_loopback());
    for _ in 0..100 {
        request(addr)
    }
    for clients in [1, 8] {
        let barrier = Barrier::new(clients);
        let mut samples = std::thread::scope(|scope| {
            let workers = (0..clients)
                .map(|_| {
                    scope.spawn(|| {
                        let mut times = Vec::new();
                        barrier.wait();
                        let start = Instant::now();
                        while start.elapsed() < Duration::from_secs(2) {
                            let begin = Instant::now();
                            request(addr);
                            times.push(begin.elapsed());
                        }
                        times
                    })
                })
                .collect::<Vec<_>>();
            workers
                .into_iter()
                .flat_map(|worker| worker.join().unwrap())
                .collect::<Vec<_>>()
        });
        samples.sort_unstable();
        let n = samples.len();
        let q = |percent: usize| samples[(n * percent).div_ceil(100) - 1];
        println!(
            "clients={clients} n={n} median={:?} p95={:?} p99={:?}",
            q(50),
            q(95),
            q(99)
        );
    }
}
