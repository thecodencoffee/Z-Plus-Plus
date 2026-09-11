use std::{fs, process::Command};
#[test]
#[ignore = "native ABI 2 gate"]
fn native_runtime_rejects_invalid_operations_and_resource_exhaustion() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("invalid-operation.z");
    for (code, expected) in [
        ("Print 1 / 0.", "division by zero"),
        ("Print item 2 of (list of 1).", "index"),
        (
            "If 1.\nPrint 1.\nEnd if.",
            "condition requires true or false",
        ),
        ("Print 1 + \"x\".", "number"),
        (
            "Function recurse.\nReturn call recurse.\nEnd function.\nCall recurse.",
            "nesting exceeds 256",
        ),
        (
            "Let tree be list of 1.\nFor each count in (call range with 0, 30).\nSet tree to list of tree, tree.\nEnd for.\nPrint tree.",
            "rendered value exceeds 16 MiB",
        ),
    ] {
        fs::write(&source, code).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_zpp-driver"))
            .arg(&source)
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(3),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(expected),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
