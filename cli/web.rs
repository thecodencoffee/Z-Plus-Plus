//! Development supervisor. Build each revision privately before replacing the live child.
use super::*;
use std::{
    collections::BTreeMap,
    process::{Child, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread::sleep,
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
static STOP: AtomicBool = AtomicBool::new(false);
const POLL: Duration = Duration::from_millis(100);
struct Build(tempfile::TempDir);
impl Build {
    fn compile(source: &Path) -> Result<Self> {
        let start = Instant::now();
        let dir = tempfile::tempdir()?;
        let status = Command::new(env::current_exe()?)
            .arg("build")
            .arg(source)
            .arg("-o")
            .arg(dir.path().join("app.exe"))
            .status()?;
        if !status.success() {
            return Err("build failed".into());
        }
        eprintln!("Compiled in {:.2?}", start.elapsed());
        Ok(Self(dir))
    }
    fn launch(self, dev: bool) -> Result<Running> {
        let path = self.0.path();
        let mut cmd = Command::new(path.join("app.exe"));
        cmd.env("ZPP_SWIFT_CONTROL", path);
        if !dev {
            cmd.env("ZPP_SWIFT_PORT", "0").stdout(Stdio::null());
        } else {
            cmd.env("ZPP_SWIFT_LOG", "1");
        }
        let child = cmd.spawn()?;
        let mut running = Running {
            child,
            build: self,
            origin: String::new(),
        };
        for _ in 0..100 {
            if let Some(status) = running.child.try_wait()? {
                return Err(format!("application exited during startup ({status})").into());
            }
            if let Ok(port) = fs::read_to_string(running.build.0.path().join("ready"))
                && let Ok(port) = port.parse::<u16>()
            {
                running.origin = format!("http://127.0.0.1:{port}");
                eprintln!("Docs at {}/docs", running.origin);
                return Ok(running);
            }
            if STOP.load(Ordering::Relaxed) {
                break;
            }
            sleep(POLL)
        }
        Err("SwiftAPI did not report startup within 10 seconds".into())
    }
}
struct Running {
    child: Child,
    build: Build,
    origin: String,
}
impl Drop for Running {
    fn drop(&mut self) {
        let _ = fs::File::create_new(self.build.0.path().join("stop"));
        for _ in 0..50 {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            sleep(POLL);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
fn snapshot(dir: &Path, out: &mut BTreeMap<PathBuf, (std::time::SystemTime, u64)>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let e = entry?;
        let name = e.file_name();
        if name.to_string_lossy().starts_with('.') || name == "target" || name == "node_modules" {
            continue;
        }
        let ty = e.file_type()?;
        if ty.is_dir() {
            snapshot(&e.path(), out)?
        }
        if ty.is_file() && e.path().extension().is_some_and(|s| s == "z") {
            let m = e.metadata()?;
            out.insert(e.path(), (m.modified()?, m.len()));
        }
    }
    Ok(())
}
fn watch(source: &Path) -> Result<()> {
    ctrlc::set_handler(|| STOP.store(true, Ordering::Relaxed))?;
    let root = source
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut active: Option<Running> = None;
    let mut previous = None;
    while !STOP.load(Ordering::Relaxed) {
        let mut files = BTreeMap::new();
        snapshot(root, &mut files)?;
        if previous.as_ref() != Some(&files) {
            previous = Some(files);
            sleep(POLL);
            match Build::compile(source) {
                Ok(build) => {
                    drop(active.take());
                    match build.launch(true) {
                        Ok(server) => active = Some(server),
                        Err(e) => eprintln!("{e}. Waiting for changes."),
                    }
                }
                Err(e) => eprintln!("{e}. Waiting for changes."),
            }
        }
        if let Some(server) = &mut active
            && let Some(status) = server.child.try_wait()?
        {
            eprintln!("Server exited ({status}). Waiting for changes.");
            active = None;
        }
        sleep(POLL);
    }
    Ok(())
}
fn get(server: &Running, path: &str) -> Result<(u16, String)> {
    if !path.starts_with('/') || path.starts_with("//") {
        return Err("expected a local path".into());
    }
    let agent = ureq::Agent::config_builder()
        .proxy(None)
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(5)))
        .build()
        .new_agent();
    let mut response = agent.get(format!("{}{path}", server.origin)).call()?;
    Ok((
        response.status().as_u16(),
        response.body_mut().read_to_string()?,
    ))
}
pub fn command(mode: &str, source: &Path) -> Result<()> {
    if mode == "dev" {
        return watch(source);
    }
    let server = Build::compile(source)?.launch(false)?;
    if mode == "export" {
        let (status, page) = get(&server, "/")?;
        if status != 200
            || !page.starts_with("<!doctype html>")
            || page.contains("data-collection=")
        {
            return Err("export requires an HTML home page without live collections".into());
        }
        print!("{page}");
    } else if mode == "docs" {
        let (status, doc) = get(&server, "/openapi.json")?;
        if status != 200 {
            return Err("missing OpenAPI document".into());
        }
        let doc: serde_json::Value = serde_json::from_str(&doc)?;
        println!("{}", serde_json::to_string_pretty(&doc)?);
    } else {
        let tests: Vec<serde_json::Value> =
            serde_json::from_slice(&fs::read(source.with_file_name("tests.json"))?)?;
        if tests.is_empty() {
            return Err("tests.json contains no tests".into());
        }
        for test in tests {
            let path = test["get"].as_str().ok_or("missing get path")?;
            let (status, body) = get(&server, path)?;
            if test["status"] != status
                || test
                    .get("contains")
                    .is_some_and(|v| !v.as_str().is_some_and(|s| body.contains(s)))
            {
                return Err(format!("GET {path} failed, received HTTP {status}").into());
            }
            println!("PASS GET {path} ({status})");
        }
    }
    Ok(())
}
