use std::{fs, process::Command};
fn run(code: &str) -> std::process::Output {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("control.z");
    fs::write(&path, code).unwrap();
    Command::new(env!("CARGO_BIN_EXE_hydrogen"))
        .arg(path)
        .output()
        .unwrap()
}
#[test]
#[ignore = "native ABI 3 gate"]
fn conditions_scopes_and_short_circuit() {
    let result = run(
        "Let cloud be 9.\nIf cloud is greater than 5.\n    Let cloud be 20.\n    Print cloud.\nElse.\n    Print 0.\nEnd if.\nPrint cloud.\nPrint false and (1 / 0 is equal to 0).\nPrint true or (1 / 0 is equal to 0).\n",
    );
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"20\n9\nfalse\ntrue\n");
}
#[test]
#[ignore = "native ABI 3 gate"]
fn while_nested_break_continue() {
    let result = run(
        "Let a be 0.\nLet total be 0.\nWhile a < 6.\n    Set a to a + 1.\n    If a % 2 == 0.\n        Continue.\n    End if.\n    Let b be 0.\n    While true.\n        Set b to b + 1.\n        If b > 3.\n            Break.\n        End if.\n        Set total to total + a * b.\n    End while.\nEnd while.\nPrint total.\n",
    );
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"54\n");
}
#[test]
fn reject_invalid_control_flow() {
    for code in [
        "Break.",
        "Continue.",
        "Return 2.",
        "If true.\n Let hidden be 5.\nEnd if.\nPrint hidden.",
    ] {
        let s = hydrogen::source::SourceFile::new(0, "bad.z", code.into());
        assert!(hydrogen::compile(&s).is_err());
    }
}
