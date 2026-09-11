use std::{fs, process::Command};
#[test]
#[ignore = "native ABI 2 gate"]
fn user_written_sort_and_list_value_semantics() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("sort.z");
    fs::write(&file,"Function orderValues using values.\n Let count be call length with values.\n Let i be 0.\n While i < count.\n  Let j be 0.\n  While j + 1 < count - i.\n   If (item j of values) > (item (j + 1) of values).\n    Let saved be item j of values.\n    Set item j of values to item (j + 1) of values.\n    Set item (j + 1) of values to saved.\n   End if.\n   Set j to j + 1.\n  End while.\n  Set i to i + 1.\n End while.\n Return values.\nEnd function.\nLet original be list of 9, -2, 17, 3, 3, 0.\nPrint call orderValues with original.\nPrint original.\nPrint call join with (call split with \"a|b|c\", \"|\"), \"-\".\n").unwrap();
    let r = Command::new(env!("CARGO_BIN_EXE_zpp-driver"))
        .arg(file)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(
        r.stdout,
        b"[-2, 0, 3, 3, 9, 17]\n[9, -2, 17, 3, 3, 0]\na-b-c\n"
    );
}
