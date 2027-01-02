use std::{fs, process::Command};
#[test]
fn invalid_record_definitions_and_construction() {
    for text in [
        "Structure Sample with x, x.",
        "Structure Sample.\nStructure Sample.",
        "Let x be new Missing.",
        "Structure Sample with x.\nLet x be new Sample.",
        "Structure Sample.\nFunction Sample.\nReturn.\nEnd function.",
    ] {
        let source = hydro::source::SourceFile::new(0, "record.hydro", text.into());
        assert!(hydro::compile(&source).is_err(), "{text}");
    }
}
#[test]
#[ignore = "native ABI 4 gate"]
fn programmer_defined_records_modules_and_value_semantics() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("models.hydro"),
        "Structure InventedCargo with label, mass.\nExport InventedCargo.",
    )
    .unwrap();
    let root = dir.path().join("main.hydro");
    fs::write(&root,"Use \"models.hydro\" as models.\nFunction heavier using cargo, extra.\nSet field mass of cargo to (field mass of cargo) + extra.\nReturn cargo.\nEnd function.\nLet original be new InventedCargo from models with \"ore\", 7.\nLet changed be call heavier with original, 5.\nPrint field mass of original.\nPrint field mass of changed.\nPrint field label of changed.\nPrint original == changed.\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_hydro"))
        .arg(&root)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stdout, b"7\n12\nore\nfalse\n");
    fs::write(&root,"Structure Sample with x.\nLet sample be new Sample with 1.\nPrint field missing of sample.").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_hydro"))
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&out.stderr).contains("no field 'missing'"));
}
