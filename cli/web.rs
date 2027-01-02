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
        cmd.env("HYDROGEN_SWIFT_CONTROL", path);
        if !dev {
            cmd.env("HYDROGEN_SWIFT_PORT", "0").stdout(Stdio::null());
        } else {
            cmd.env("HYDROGEN_SWIFT_LOG", "1");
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
    let mut response = fetch(server, path)?;
    Ok((
        response.status().as_u16(),
        response.body_mut().read_to_string()?,
    ))
}
fn fetch(server: &Running, path: &str) -> Result<ureq::http::Response<ureq::Body>> {
    let agent = ureq::Agent::config_builder()
        .proxy(None)
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(5)))
        .build()
        .new_agent();
    Ok(agent.get(format!("{}{path}", server.origin)).call()?)
}
fn static_page(page: &str) -> bool {
    page.starts_with("<!doctype html>")
        && !page.contains("data-collection=")
        && !page.contains("data-submit=")
        && !page.contains("data-event=")
        && !page.contains("data-shared=")
}

/// Export only explicitly selected static GET routes. Stage before creating the destination.
pub fn site(source: &Path, manifest: &Path, dest: &Path) -> Result<()> {
    let paths: Vec<String> = serde_json::from_slice(&fs::read(manifest)?)?;
    if dest.try_exists()? || !paths.iter().any(|p| p == "/") {
        return Err("choose a new output directory and include / in the manifest".into());
    }
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let staging = tempfile::tempdir_in(parent)?;
    let server = Build::compile(source)?.launch(false)?;
    for path in paths {
        if !path.starts_with('/')
            || path.contains("//")
            || path
                .split('/')
                .any(|p| p.starts_with('.') || p.ends_with('.'))
            || !path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
        {
            return Err(format!("invalid export path {path}").into());
        }
        let mut response = fetch(&server, &path)?;
        let kind = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .to_owned();
        if response.status() != 200 {
            return Err(format!("GET {path} returned {}", response.status()).into());
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit(16777216)
            .read_to_vec()?;
        let mut file = staging.path().join(&path[1..]);
        if kind == "text/html" && static_page(std::str::from_utf8(&bytes)?) {
            if !path.ends_with(".html") {
                file.push("index.html")
            }
        } else if !matches!(
            (
                kind.as_str(),
                file.extension().and_then(|s| s.to_str()).unwrap_or("")
            ),
            ("text/css", "css")
                | ("image/png", "png")
                | ("image/jpeg", "jpg" | "jpeg")
                | ("image/avif", "avif")
                | ("image/webp", "webp")
                | ("image/gif", "gif")
                | ("image/x-icon", "ico")
                | ("font/woff", "woff")
                | ("font/woff2", "woff2")
                | ("font/ttf", "ttf")
        ) {
            return Err(format!(
                "expected a static page or matching image, font or CSS asset at {path}"
            )
            .into());
        }
        fs::create_dir_all(file.parent().ok_or("invalid output path")?)?;
        fs::File::create_new(file)?.write_all(&bytes)?;
    }
    fs::create_dir(dest)?;
    for item in fs::read_dir(staging.path())? {
        let item = item?;
        fs::rename(item.path(), dest.join(item.file_name()))?;
    }
    Ok(())
}
pub fn command(mode: &str, source: &Path) -> Result<()> {
    if mode == "dev" {
        return watch(source);
    }
    let server = Build::compile(source)?.launch(false)?;
    if mode == "export" {
        let (status, page) = get(&server, "/")?;
        if status != 200 || !static_page(&page) {
            return Err("export requires an HTML home page without live collections".into());
        }
        print!("{page}");
    } else if matches!(mode, "docs" | "client" | "client-types") {
        let (status, doc) = get(&server, "/openapi.json")?;
        if status != 200 {
            return Err("missing OpenAPI document".into());
        }
        let doc: serde_json::Value = serde_json::from_str(&doc)?;
        if mode == "client-types" {
            print!("{}", crate::client::declarations(&doc)?);
        } else if mode == "client" {
            // Serialize the JSON document as data, never as executable code.
            let document = serde_json::to_string(&doc)?;
            println!(
                "export const contract = JSON.parse({});",
                serde_json::to_string(&document)?
            );
            print!("{}", include_str!("client.mjs"));
        } else {
            println!("{}", serde_json::to_string_pretty(&doc)?);
        }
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

/// Stage a self-contained runtime folder without writing into an existing directory.
pub fn bundle(source: &Path, dest: &Path, assets: Option<&Path>) -> Result<()> {
    if dest.try_exists()? {
        return Err("choose a new bundle directory".into());
    }
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let stage = tempfile::tempdir_in(parent)?;
    let output = stage
        .path()
        .join(if cfg!(windows) { "app.exe" } else { "app" });
    let status = Command::new(env::current_exe()?)
        .arg("build")
        .arg(source)
        .arg("-o")
        .arg(output)
        .arg("--portable")
        .status()?;
    if !status.success() {
        return Err("bundle build failed".into());
    }
    if cfg!(target_os = "linux") {
        let runtime = "libhydrogen_runtime.so";
        fs::copy(runtime_dir()?.join(runtime), stage.path().join(runtime))?;
    }
    if let Some(dir) = assets {
        let target = stage.path().join("assets");
        fs::create_dir(&target)?;
        for file in fs::read_dir(dir)? {
            let file = file?;
            let name = file.file_name();
            let key = name.to_str().ok_or("expected ASCII asset filename")?;
            if !file.file_type()?.is_file()
                || key.starts_with('.')
                || !key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
            {
                return Err("use a flat asset directory containing regular, non-hidden files with simple filenames".into());
            }
            fs::copy(file.path(), target.join(&name))?;
        }
    }
    fs::create_dir(dest)?;
    for entry in fs::read_dir(stage.path())? {
        let entry = entry?;
        fs::rename(entry.path(), dest.join(entry.file_name()))?;
    }
    Ok(())
}
