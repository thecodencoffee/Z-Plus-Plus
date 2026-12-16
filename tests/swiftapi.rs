use std::{fs, process::Command};
use zpp::{
    codegen::{Backend, WindowsLlvm},
    project::compile,
    source::SourceFile,
};
const HELLO: &str = include_str!("../examples/swiftapi/hello.z");

#[test]
fn callback_is_resolved_before_execution() {
    let project = compile(SourceFile::new(0, "hello.z", HELLO.into()));
    let ir = project.compilation.unwrap().ir;
    let llvm = WindowsLlvm.emit(&ir);
    assert!(
        llvm.lines()
            .any(|l| l.contains("call ptr @z_swift_route_v1") && l.contains("ptr @function1"))
    );
    assert!(llvm.contains("call ptr @z_swift_serve_v1"));
    for (old, new, code) in [
        ("\"GET\"", "\"MISSING\"", "Z2201"),
        ("\"/\"", "\"/{id}/{id}\"", "Z2202"),
        (", home)", ", absent)", "Z2203"),
        ("using request", "using request, other", "Z2203"),
        ("route from", "missing from", "Z2103"),
    ] {
        let errors = compile(SourceFile::new(0, "hello.z", HELLO.replace(old, new)))
            .compilation
            .unwrap_err();
        assert_eq!(errors[0].code, code, "{errors:?}");
        assert!(errors[0].span.start > 0)
    }
}
#[test]
fn scaffold_is_valid_and_never_overwrites() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("demo");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_zpp-driver"));
    cmd.arg("new").arg(&dir).args(["--template", "swiftapi"]);
    assert!(cmd.status().unwrap().success());
    let path = dir.join("main.z");
    assert!(
        Command::new(env!("CARGO_BIN_EXE_zpp-driver"))
            .arg("check")
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    fs::write(&path, "user code").unwrap();
    assert!(!cmd.output().unwrap().status.success());
    assert_eq!(fs::read_to_string(path).unwrap(), "user code");
}

#[test]
fn inline_duplicate_patterns_report_the_second_route() {
    let source = HELLO.replace(
        "list of ",
        "list of (call route from web with \"GET\", \"/\", home), ",
    );
    let errors = compile(SourceFile::new(0, "duplicate.z", source))
        .compilation
        .unwrap_err();
    assert_eq!(errors[0].code, "Z2204")
}
