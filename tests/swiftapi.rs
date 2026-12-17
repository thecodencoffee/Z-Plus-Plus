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

#[test]
fn invalid_contracts_have_source_diagnostics() {
    for (expr, code) in [
        (
            "new Service from web with \"a\", \"request\", (list of \"a\"), nothing, nothing",
            "Z2206",
        ),
        ("new Bounds from web with 0, 10, 1", "Z2206"),
        ("new Response from web with 700, nothing", "Z2206"),
        (
            "new Card from ui with (list of (new Page from ui with \"Nested\", empty list))",
            "Z2207",
        ),
        ("call callback from web with missing", "Z2205"),
    ] {
        let source = format!(
            "Use \"std:SwiftAPI\" as web.\nUse \"std:SwiftUI\" as ui.\nLet invalid be {expr}."
        );
        let result = compile(SourceFile::new(0, "bad.z", source));
        let errors = result.compilation.unwrap_err();
        assert_eq!(errors[0].code, code, "{errors:?}");
        assert_eq!(result.sources[0].position(errors[0].span.start).0, 2)
    }
}

#[test]
fn named_application_graph() {
    let source = include_str!("../examples/swiftapi/contracts.z");
    for (old, new, code) in [
        ("group, blocked", "group, group, blocked", "Z2204"),
        (
            "group, blocked",
            "group, (call route from web with \"POST\", \"/v1/items\", echo), blocked",
            "Z2204",
        ),
        ("config, shared", "config, config, shared", "Z2208"),
        (
            "\"application\", empty list",
            "\"application\", (list of \"shared\")",
            "Z2208",
        ),
        (
            "list of \"label\", \"shared\"",
            "list of \"absent\"",
            "Z2208",
        ),
        (
            "\"shared\", \"request\"",
            "\"shared\", \"application\"",
            "ok",
        ),
    ] {
        let result = compile(SourceFile::new(0, "graph.z", source.replace(old, new))).compilation;
        if code == "ok" {
            assert!(result.is_ok());
            continue;
        }
        let errors = result.unwrap_err();
        assert_eq!(errors[0].code, code, "{errors:?}");
    }
}

#[test]
fn named_route_parameter_mismatch() {
    let src = include_str!("../examples/swiftapi/catalog.z")
        .replace("field id of field params", "field userId of field params");
    let errors = compile(SourceFile::new(0, "catalog.z", src))
        .compilation
        .unwrap_err();
    assert_eq!(errors[0].code, "Z2209");
    assert!(errors[0].message.contains("userId") && errors[0].message.contains("{id}"));
}

#[test]
fn style_units_and_property_diagnostics() {
    for (property, value) in [
        ("padding", "2 apples"),
        ("display", "diagonal"),
        ("width", "10px; color:red"),
        ("unsupported", "10px"),
    ] {
        let src = format!(
            r#"Use "std:SwiftUI" as ui.
Let rule be new Style from ui with "{property}", "{value}", "all"."#
        );
        let errors = compile(SourceFile::new(0, "style.z", src))
            .compilation
            .unwrap_err();
        assert_eq!(errors[0].code, "Z2206");
    }
}
