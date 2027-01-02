use std::{fs, process::Command};
#[test]
#[ignore = "native ABI 3 gate"]
fn runtime_values_bindings_and_lexical_scope() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("values.z");
    fs::write(&source,"Let nebulaQuantity be 17.\nLet message be \"Hello\".\nSet nebulaQuantity to nebulaQuantity * 3 + 2.\nPrint nebulaQuantity.\nPrint message + \" world\".\nPrint 0.1 + 0.2.\nPrint true.\nPrint nothing.\n").unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_hydrogen"))
        .arg(source)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        String::from_utf8(result.stdout).unwrap(),
        "53\nHello world\n3/10\ntrue\nnothing\n"
    );
}
#[test]
fn invalid_names_are_compile_errors() {
    for code in [
        "Print notDeclared.",
        "Set strangeThing to 7.",
        "Let star be 1.\nLet star be 2.",
    ] {
        let source = hydrogen::source::SourceFile::new(0, "bad.z", code.into());
        assert!(
            hydrogen::compile(&source)
                .unwrap_err()
                .iter()
                .any(|d| d.code.starts_with("Z2"))
        );
    }
}
