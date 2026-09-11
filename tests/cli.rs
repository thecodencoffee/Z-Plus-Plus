use std::{fs, process::Command};
fn driver() -> Command {
    Command::new(env!("CARGO_BIN_EXE_zpp-driver"))
}
#[test]
fn version() {
    let result = driver().arg("--version").output().unwrap();
    assert!(result.status.success());
    assert!(String::from_utf8_lossy(&result.stdout).starts_with("Z++ 0.2.0-alpha.1"));
}
#[test]
fn no_partial_execution() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("bad.z");
    fs::write(&file, "Find inequalities of x>0.\nFind inequalities of x>0").unwrap();
    let result = driver().arg(file).output().unwrap();
    assert_eq!(result.status.code(), Some(1));
    assert!(result.stdout.is_empty());
    assert!(String::from_utf8_lossy(&result.stderr).contains("Z1001"));
}
#[test]
fn invalid_utf8() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("bad.z");
    fs::write(&file, [0xff]).unwrap();
    let result = driver().arg(file).output().unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&result.stderr).contains("UTF-8"));
}
#[test]
fn missing_file() {
    assert_eq!(
        driver()
            .arg("does-not-exist.z")
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
}
#[test]
fn json_diagnostics() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("bad.z");
    fs::write(&file, "Find inequalities of x>0").unwrap();
    let result = driver()
        .args(["check"])
        .arg(file)
        .arg("--json")
        .output()
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(json["diagnostics"][0]["code"], "Z1001");
}
