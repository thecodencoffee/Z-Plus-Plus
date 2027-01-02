use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};
fn execute(code: &str, input: &str) -> std::process::Output {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("functions.z");
    fs::write(&file, code).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_hydrogen"))
        .arg(file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}
#[test]
#[ignore = "native ABI 3 gate"]
fn recursion_arguments_returns_and_runtime_input() {
    let code = "Function productChain using number.\n If number <= 1.\n  Return 1.\n End if.\n Return number * (call productChain with number - 1).\nEnd function.\nLet number be call integer with (call input).\nPrint call productChain with number.\n";
    for (input, expected) in [("5\n", "120\n"), ("12\n", "479001600\n")] {
        let r = execute(code, input);
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        assert_eq!(r.stdout, expected.as_bytes());
    }
}
#[test]
#[ignore = "native ABI 3 gate"]
fn generated_program_has_no_predefined_identifiers() {
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let name = format!("creative_{seed}");
    let variable = format!("quantity_{}", seed % 100000);
    let n = (seed % 25 + 10) as i64;
    let code = format!(
        "Function {name} using {variable}.\n Let total be 0.\n Let cursor be 0.\n While cursor < {variable}.\n  If cursor % 2 == 0.\n   Set total to total + cursor * 3.\n  Else.\n   Set total to total - cursor.\n  End if.\n  Set cursor to cursor + 1.\n End while.\n Return total.\nEnd function.\nLet invented be {n}.\nPrint call {name} with invented.\n"
    );
    let expected: i64 = (0..n).map(|i| if i % 2 == 0 { i * 3 } else { -i }).sum();
    let r = execute(&code, "");
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(r.stdout, format!("{expected}\n").as_bytes());
}
#[test]
#[ignore = "native ABI 3 gate"]
fn mutual_recursion_and_returns_inside_loops() {
    let r = execute(
        "Function even using n.\n If n == 0.\n  Return true.\n End if.\n Return call odd with n - 1.\nEnd function.\nFunction odd using n.\n If n == 0.\n  Return false.\n End if.\n Return call even with n - 1.\nEnd function.\nFunction locate using limit.\n For each candidate in (call range with 0, limit).\n  If call even with candidate.\n   If candidate > 5.\n    Return candidate.\n   End if.\n  End if.\n End for.\n Return nothing.\nEnd function.\nPrint call locate with 20.\n",
        "",
    );
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(r.stdout, b"6\n");
}
#[test]
fn invalid_function_programs() {
    for s in [
        "Call unknown.",
        "Function one using n.\n Return n.\nEnd function.\nCall one.",
        "Function one using n, n.\nReturn n.\nEnd function.",
        "Function one.\nLet hidden be 2.\nEnd function.\nPrint hidden.",
    ] {
        let source = hydrogen::source::SourceFile::new(0, "bad.z", s.into());
        assert!(hydrogen::compile(&source).is_err());
    }
}

#[test]
fn async_context_and_future_ownership_are_checked() {
    let header = "Async function work using value.\n Return value.\nEnd function.\n";
    for body in [
        "Call work with 1.",
        "Print await (call work with 1).",
        "Let pending be call work with 1.",
        "Print list of (call work with 1).",
        "Async function bad.\n Return await 1.\nEnd function.",
        "Async function bad.\n Return await (call length with \"text\").\nEnd function.",
        "Async function bad.\n Return await (call work).\nEnd function.",
        "Async function bad.\n Return call work with 1.\nEnd function.",
    ] {
        let source = hydrogen::source::SourceFile::new(0, "bad.z", format!("{header}{body}"));
        assert!(hydrogen::compile(&source).is_err(), "{body}");
    }
    let source = hydrogen::source::SourceFile::new(
        0,
        "valid.z",
        format!(
            "{header}Function await using x.\n Return x.\nEnd function.\nPrint call await with 1.\nAsync function run using x.\n Let dead be 11.\n Return x + (await (call work with x)) + x.\nEnd function."
        ),
    );
    let program = hydrogen::compile(&source).unwrap();
    let block = &program.ir.functions[3].blocks[0];
    let hydrogen::ir::Terminator::Suspend { live, .. } = &block.terminator else {
        panic!("missing suspension")
    };
    assert_eq!(live, &[0]);
}
