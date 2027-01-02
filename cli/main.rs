mod client;
mod linux;
mod web;
use hydrogen::{
    codegen::{Backend, WindowsLlvm},
    source::{MAX_SOURCE_BYTES, SourceFile},
};
use std::{
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("error[Z3001]: {message}");
            ExitCode::from(2)
        }
    }
}
fn run() -> Result<u8, String> {
    let mut args: Vec<_> = env::args_os().skip(1).collect();
    if args.len() == 4 && args[0] == "new" && args[2] == "--template" && args[3] == "swiftapi" {
        let root = PathBuf::from(&args[1]);
        fs::create_dir(&root).map_err(|e| e.to_string())?;
        fs::write(
            root.join("main.z"),
            include_str!("../examples/swiftapi/catalog.z"),
        )
        .map_err(|e| e.to_string())?;
        fs::write(
            root.join("README.md"),
            include_str!("../examples/swiftapi/README.md"),
        )
        .map_err(|e| e.to_string())?;
        fs::write(
            root.join("tests.json"),
            include_str!("../examples/swiftapi/tests.json"),
        )
        .map_err(|e| e.to_string())?;
        return Ok(0);
    }
    if matches!(args.len(), 3 | 4) && args[0] == "bundle" {
        return web::bundle(
            Path::new(&args[1]),
            Path::new(&args[2]),
            args.get(3).map(Path::new),
        )
        .map(|_| 0)
        .map_err(|e| e.to_string());
    }
    if args.len() == 4 && args[0] == "export-site" {
        return web::site(
            Path::new(&args[1]),
            Path::new(&args[2]),
            Path::new(&args[3]),
        )
        .map(|_| 0)
        .map_err(|e| e.to_string());
    }
    if args.len() == 1 && args[0] == "--version" {
        println!(
            "Hydrogen {} (English computation core; runtime ABI 3)",
            env!("CARGO_PKG_VERSION")
        );
        return Ok(0);
    }
    if args.is_empty() || args[0] == "--help" {
        println!(
            "Hydrogen\n  hydrogen new <directory> --template swiftapi\n  hydrogen bundle <file.z> <new-directory> [assets-directory]\n  hydrogen export-site <file.z> <paths.json> <new-directory>\n  hydrogen dev|test|docs|client|client-types|export|run [file.z]\n  hydrogen <file.z>\n  hydrogen check <file.z> [--json]\n  hydrogen build <file.z> -o <program.exe>\n  hydrogen dump <tokens|ast|hir|ir|llvm> <file.z>\n  hydrogen --version"
        );
        return Ok(0);
    }
    if args.len() <= 2
        && matches!(
            args[0].to_str(),
            Some("dev" | "test" | "docs" | "client" | "client-types" | "export" | "run")
        )
    {
        let source = args
            .get(1)
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("main.z"));
        if args[0] != "run" {
            return web::command(args[0].to_str().unwrap(), &source)
                .map(|_| 0)
                .map_err(|e| e.to_string());
        }
        args = vec![source.into_os_string()];
    }
    let (mode, index) = if matches!(args[0].to_str(), Some("check" | "build" | "dump")) {
        (
            args[0].to_str().unwrap(),
            if args[0] == "dump" { 2 } else { 1 },
        )
    } else {
        ("run", 0)
    };
    let path = PathBuf::from(args.get(index).ok_or("missing .z source path")?);
    if path.extension().and_then(|e| e.to_str()) != Some("z") {
        return Err("source files must use the .z extension".into());
    }
    let valid = match mode {
        "run" => args.len() == 1,
        "check" => args.len() == 2 || args.len() == 3 && args[2] == "--json",
        "build" => {
            (args.len() == 4 || args.len() == 5 && args[4] == "--portable") && args[2] == "-o"
        }
        "dump" => args.len() == 3,
        _ => false,
    };
    if !valid {
        return Err("invalid arguments; use hydrogen --help".into());
    }
    let file = fs::File::open(&path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let mut data = Vec::new();
    file.take((MAX_SOURCE_BYTES + 1) as u64)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() > MAX_SOURCE_BYTES {
        return Err("source exceeds 1 MiB limit".into());
    }
    let text = String::from_utf8(data).map_err(|_| "source must be valid UTF-8")?;
    let source = SourceFile::new(0, &path, text);
    let project = hydrogen::project::compile(source);
    let compilation = match project.compilation {
        Ok(c) => c,
        Err(errors) => {
            if args.last().is_some_and(|a| a == "--json") {
                println!(
                    "{}",
                    serde_json::json!({"diagnostics":errors.iter().map(|e|e.json(&project.sources[e.span.source as usize])).collect::<Vec<_>>()})
                );
            } else {
                for e in errors {
                    eprint!("{}", e.render(&project.sources[e.span.source as usize]));
                }
            }
            return Ok(1);
        }
    };
    if mode == "check" {
        if args.last().is_some_and(|a| a == "--json") {
            println!("{{\"diagnostics\":[]}}");
        }
        return Ok(0);
    }
    let llvm = WindowsLlvm.emit(&compilation.ir);
    if mode == "dump" {
        match args[1].to_str() {
            Some("tokens") => println!("{:#?}", compilation.tokens),
            Some("ast") => println!("{:#?}", compilation.ast),
            Some("hir") => println!("{:#?}", compilation.hir),
            Some("ir") => println!("{:#?}", compilation.ir),
            Some("llvm") => print!("{llvm}"),
            _ => return Err("unknown dump stage".into()),
        }
        return Ok(0);
    }
    if cfg!(all(target_os = "linux", target_arch = "x86_64"))
        && let Some(llc) = env::var_os("HYDROGEN_LLC")
    {
        let output = (mode == "build").then(|| PathBuf::from(&args[3]));
        return linux::compile(
            &compilation.ir,
            Path::new(&llc),
            output,
            mode == "build" && args.len() == 5,
        );
    }
    if !cfg!(all(windows, target_arch = "x86_64")) {
        return Err("native execution currently supports Windows x86-64 only".into());
    }
    let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let ll = temp.path().join("module.ll");
    let exe = temp.path().join("program.exe");
    fs::write(&ll, llvm).map_err(|e| e.to_string())?;
    link(&ll, &exe)?;
    let runtime = runtime_dir()?.join("hydrogen_runtime.dll");
    fs::copy(&runtime, temp.path().join("hydrogen_runtime.dll"))
        .map_err(|e| format!("cannot stage native runtime: {e}"))?;
    if mode == "build" {
        let output = PathBuf::from(&args[3]);
        if output.extension().and_then(|e| e.to_str()) != Some("exe") {
            return Err("Windows build output must end in .exe".into());
        }
        if output.exists() {
            return Err("build output already exists; choose a new path".into());
        }
        let destination = output
            .parent()
            .unwrap_or(Path::new("."))
            .join("hydrogen_runtime.dll");
        let bytes = fs::read(&runtime).map_err(|e| e.to_string())?;
        if destination.exists() {
            if fs::read(&destination).map_err(|e| e.to_string())? != bytes {
                return Err(
                    "a different hydrogen_runtime.dll already exists beside the build output"
                        .into(),
                );
            }
        } else {
            let mut dll = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&destination)
                .map_err(|e| e.to_string())?;
            dll.write_all(&bytes).map_err(|e| e.to_string())?;
        }
        // create_new avoids silently replacing an existing executable or user file.
        let mut target = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&output)
            .map_err(|e| format!("cannot create {}: {e}", output.display()))?;
        let mut input = fs::File::open(exe).map_err(|e| e.to_string())?;
        io::copy(&mut input, &mut target).map_err(|e| e.to_string())?;
        target.flush().map_err(|e| e.to_string())?;
        return Ok(0);
    }
    let status = Command::new(&exe)
        .status()
        .map_err(|e| format!("cannot execute native program: {e}"))?;
    Ok(status
        .code()
        .and_then(|c| u8::try_from(c).ok())
        .unwrap_or(3))
}
fn link(ll: &Path, exe: &Path) -> Result<(), String> {
    let home = env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .ok_or("missing compiler directory")?
        .to_path_buf();
    let clang = env::var_os("HYDROGEN_CLANG")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join("toolchain/clang.exe"));
    let lib = runtime_dir()?.join("hydrogen_runtime.dll.lib");
    if !clang.is_file() || !lib.is_file() {
        return Err("LLVM backend or ABI 3 runtime import library missing. Build the workspace or install the full Hydrogen distribution (see docs/BUILDING.md).".into());
    }
    let result = Command::new(&clang)
        .args([
            "--target=x86_64-pc-windows-msvc",
            "-O2",
            "-nostdlib",
            "-fuse-ld=lld",
            "-Wl,/entry:hydrogen_entry,/subsystem:console,/timestamp:0,/nodefaultlib",
        ])
        .arg(ll)
        .arg(lib)
        .arg("-o")
        .arg(exe)
        .output()
        .map_err(|e| format!("cannot start LLVM backend: {e}"))?;
    if !result.status.success() {
        return Err(format!(
            "native backend failed:\n{}",
            String::from_utf8_lossy(&result.stderr)
        ));
    }
    Ok(())
}
fn runtime_dir() -> Result<PathBuf, String> {
    if let Some(path) = env::var_os("HYDROGEN_RUNTIME_DIR") {
        return Ok(path.into());
    }
    env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "cannot locate runtime directory".into())
}
