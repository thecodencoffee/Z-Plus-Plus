use std::{fs, process::Command};
#[test]
#[ignore = "native ABI 2 gate"]
fn shared_iteration_over_distinct_value_types() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("iter.z");
    fs::write(&file,"Let total be 0.\nFor each value in (call range with 0, 100000000000000000000).\n    If value == 4.\n        Break.\n    End if.\n    Set total to total + value.\nEnd for.\nPrint total.\nFor each letter in \"Z🚀\".\n    Print letter.\nEnd for.\nFor each itemValue in (list of 7, 11, 13).\n    If itemValue == 11.\n        Continue.\n    End if.\n    Print itemValue.\nEnd for.\n").unwrap();
    let r = Command::new(env!("CARGO_BIN_EXE_zpp-driver"))
        .arg(file)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(String::from_utf8(r.stdout).unwrap(), "6\nZ\n🚀\n7\n13\n");
}
