//! Explicit native gate: run with HYDROGEN_CLANG and HYDROGEN_KERNEL32_LIB configured.
use std::{fs, path::Path, process::Command};
fn driver() -> Command {
    Command::new(env!("CARGO_BIN_EXE_hydrogen"))
}
fn compile(source: &Path, output: &Path) {
    let r = driver()
        .arg("build")
        .arg(source)
        .arg("-o")
        .arg(output)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
}
#[test]
#[ignore = "requires Windows x64 LLVM backend; scripts/acceptance.ps1 runs this gate"]
fn native_programs_and_reproducibility() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("unseen 数学 with spaces.z");
    let mut text = String::from("# Previously unseen generated inequalities.\n");
    let mut expected = String::new();
    for n in 1..=40 {
        let a = 7 * n + 3;
        let b = n * n + 17;
        let boundary = 3 * n - 40;
        let c = b + a * boundary;
        text.push_str(&format!("Find inequalities of {a}x+{b} > {c}.\n"));
        expected.push_str(&format!("x > {boundary}\n"));
    }
    text.push_str("Find inequalities of -(2*x+3)/4 >= +5-2*3.\n");
    expected.push_str("x <= 1/2\n");
    fs::write(&source, text).unwrap();
    let result = driver().arg(&source).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, expected.as_bytes());
    let first = dir.path().join("first.exe");
    let second = dir.path().join("second.exe");
    compile(&source, &first);
    compile(&source, &second);
    assert_eq!(
        fs::read(&first).unwrap(),
        fs::read(&second).unwrap(),
        "native output must be deterministic"
    );
    fs::remove_file(source).unwrap();
    let standalone = Command::new(first).env_clear().output().unwrap();
    assert!(standalone.status.success());
    assert_eq!(standalone.stdout, expected.as_bytes());
}
#[test]
#[ignore = "requires Windows x64 LLVM backend; scripts/acceptance.ps1 runs this gate"]
fn titles_empty_output_and_failed_build_protection() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("title.z");
    let output = dir.path().join("app.exe");
    fs::write(&source, "# Mathematics.\n").unwrap();
    compile(&source, &output);
    let r = Command::new(&output).output().unwrap();
    assert!(r.status.success());
    assert!(r.stdout.is_empty());
    let original = fs::read(&output).unwrap();
    fs::write(&source, "Find inequalities of x > 0").unwrap();
    let r = driver()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&output)
        .output()
        .unwrap();
    assert_eq!(r.status.code(), Some(1));
    assert_eq!(fs::read(&output).unwrap(), original);
    fs::write(&source, "Find inequalities of x > 0.").unwrap();
    let r = driver()
        .arg("build")
        .arg(source)
        .arg("-o")
        .arg(&output)
        .output()
        .unwrap();
    assert_eq!(r.status.code(), Some(2));
    assert_eq!(fs::read(output).unwrap(), original);
}
