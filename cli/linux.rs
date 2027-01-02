//! Opt-in Linux x64 development link using rustup's LLVM tools.
use super::*;
use hydrogen::codegen::LinuxLlvm;

fn run_tool(cmd: &mut Command) -> Result<(), String> {
    let result = cmd
        .output()
        .map_err(|e| format!("cannot execute {cmd:?}: {e}"))?;
    if result.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&result.stderr).into_owned())
    }
}
pub(super) fn compile(
    ir: &hydrogen::ir::Module,
    llc: &Path,
    output: Option<PathBuf>,
    portable: bool,
) -> Result<u8, String> {
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let ll = tmp.path().join("module.ll");
    let obj = tmp.path().join("module.o");
    let exe = tmp.path().join("application");
    fs::write(&ll, LinuxLlvm.emit(ir)).map_err(|e| e.to_string())?;
    run_tool(
        Command::new(llc)
            .args(["-filetype=obj", "-relocation-model=pic"])
            .arg(ll)
            .arg("-o")
            .arg(&obj),
    )?;
    let dir = runtime_dir()?.canonicalize().map_err(|e| e.to_string())?;
    if !dir.join("libhydrogen_runtime.so").is_file() {
        return Err("build the native runtime with cargo build --workspace".into());
    }
    run_tool(
        Command::new("cc")
            .arg(obj)
            .arg("-L")
            .arg(&dir)
            .arg("-lhydrogen_runtime")
            .args(["-Xlinker", "-rpath", "-Xlinker"])
            .arg(if portable {
                Path::new("$ORIGIN")
            } else {
                dir.as_path()
            })
            .arg("-o")
            .arg(&exe),
    )?;
    if let Some(path) = output {
        // Preserve executable permissions and avoid overwriting files across filesystems.
        let mut staged = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))
            .map_err(|e| e.to_string())?;
        let mut input = fs::File::open(exe).map_err(|e| e.to_string())?;
        io::copy(&mut input, &mut staged).map_err(|e| e.to_string())?;
        staged
            .as_file()
            .set_permissions(input.metadata().map_err(|e| e.to_string())?.permissions())
            .map_err(|e| e.to_string())?;
        staged.persist_noclobber(path).map_err(|e| e.to_string())?;
        return Ok(0);
    }
    Ok(Command::new(exe)
        .status()
        .map_err(|e| e.to_string())?
        .code()
        .unwrap_or(3) as u8)
}
