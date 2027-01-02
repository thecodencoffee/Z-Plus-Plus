use hydro::{
    codegen::{Backend, WindowsLlvm},
    project::compile,
    source::SourceFile,
};
use std::{fs, process::Command};
const HELLO: &str = include_str!("../examples/swiftapi/hello.hydro");

#[test]
fn callback_is_resolved_before_execution() {
    let project = compile(SourceFile::new(0, "hello.hydro", HELLO.into()));
    let ir = project.compilation.unwrap().ir;
    let llvm = WindowsLlvm.emit(&ir);
    assert!(
        llvm.lines()
            .any(|l| l.contains("call ptr @hydro_swift_route_v1") && l.contains("ptr @function1"))
    );
    assert!(llvm.contains("call ptr @hydro_swift_serve_v1"));
    for (old, new, code) in [
        ("\"GET\"", "\"MISSING\"", "H2201"),
        ("\"/\"", "\"/{id}/{id}\"", "H2202"),
        (", home)", ", absent)", "H2203"),
        ("using request", "using request, other", "H2203"),
        ("route from", "missing from", "H2103"),
    ] {
        let errors = compile(SourceFile::new(0, "hello.hydro", HELLO.replace(old, new)))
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
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_hydro"));
    cmd.arg("new").arg(&dir).args(["--template", "swiftapi"]);
    assert!(cmd.status().unwrap().success());
    let path = dir.join("main.hydro");
    assert!(
        Command::new(env!("CARGO_BIN_EXE_hydro"))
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
    let errors = compile(SourceFile::new(0, "duplicate.hydro", source))
        .compilation
        .unwrap_err();
    assert_eq!(errors[0].code, "H2204")
}

#[test]
fn invalid_contracts_have_source_diagnostics() {
    for (expr, code) in [
        (
            "new Service from web with \"a\", \"request\", (list of \"a\"), nothing, nothing",
            "H2206",
        ),
        ("new Bounds from web with 0, 10, 1", "H2206"),
        (
            "new Derived from ui with \"value\", \"flag\", \"choose\", (list of \"one\")",
            "H2206",
        ),
        ("new Response from web with 700, nothing", "H2206"),
        (
            "new Card from ui with (list of (new Page from ui with \"Nested\", empty list))",
            "H2207",
        ),
        ("call callback from web with missing", "H2205"),
    ] {
        let source = format!(
            "Use \"std:SwiftAPI\" as web.\nUse \"std:SwiftUI\" as ui.\nLet invalid be {expr}."
        );
        let result = compile(SourceFile::new(0, "bad.hydro", source));
        let errors = result.compilation.unwrap_err();
        assert_eq!(errors[0].code, code, "{errors:?}");
        assert_eq!(result.sources[0].position(errors[0].span.start).0, 2)
    }
}

#[test]
fn named_application_graph() {
    let source = include_str!("../examples/swiftapi/contracts.hydro");
    for (old, new, code) in [
        ("group, blocked", "group, group, blocked", "H2204"),
        (
            "group, blocked",
            "group, (call route from web with \"POST\", \"/v1/items\", echo), blocked",
            "H2204",
        ),
        ("config, shared", "config, config, shared", "H2208"),
        (
            "\"application\", empty list",
            "\"application\", (list of \"shared\")",
            "H2208",
        ),
        (
            "list of \"label\", \"shared\"",
            "list of \"absent\"",
            "H2208",
        ),
        (
            "\"shared\", \"request\"",
            "\"shared\", \"application\"",
            "ok",
        ),
    ] {
        let result =
            compile(SourceFile::new(0, "graph.hydro", source.replace(old, new))).compilation;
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
    let src = include_str!("../examples/swiftapi/catalog.hydro")
        .replace("field id of field params", "field userId of field params");
    let errors = compile(SourceFile::new(0, "catalog.hydro", src))
        .compilation
        .unwrap_err();
    assert_eq!(errors[0].code, "H2209");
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
        let errors = compile(SourceFile::new(0, "style.hydro", src))
            .compilation
            .unwrap_err();
        assert_eq!(errors[0].code, "H2206");
    }
}

#[test]
fn registration_helpers_and_branches_use_resolved_symbols() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("api.hydro"),
        r#"Use "std:SwiftAPI" as web.
Function handler using request.
    Return "ok".
End function.
Function routeFor using flag.
    If flag.
        Return call route from web with "GET", "/a", handler.
    Else.
        Return call route from web with "GET", "/b", handler.
    End if.
End function.
Function wrap using itemRoute.
    Return new Group from web with "/v1", "test", (list of itemRoute).
End function.
Function install using flag.
    Return call wrap with (call routeFor with flag).
End function.
Function requireService using name.
    Return new With from web with (call routeFor with true), (list of name).
End function.
Export requireService.
Export install.
"#,
    )
    .unwrap();
    let check = |routes: &str| {
        let source = format!(
            "Use \"std:SwiftAPI\" as web.\nUse \"api.hydro\" as api.\nCall serve from web with (list of {routes}), 0."
        );
        compile(SourceFile::new(0, dir.path().join("root.hydro"), source)).compilation
    };
    let first = "(call install from api with true)";
    let second = "(call install from api with false)";
    assert!(check(&format!("{first}, {second}")).is_ok());
    let error = check(&format!("{first}, {first}")).unwrap_err().remove(0);
    assert_eq!(error.code, "H2204");
    assert!(error.message.contains("/v1/a"));
    assert_eq!(
        check("(call requireService from api with \"missing\")").unwrap_err()[0].code,
        "H2208"
    );
    assert!(check("(call install from api with (call input))").is_ok());
}

#[test]
fn recursive_registration_helpers_converge() {
    let source = r#"Use "std:SwiftAPI" as web.
Function handler using request.
    Return "ok".
End function.
Function first using flag.
    If flag.
        Return call route from web with "GET", "/ok", handler.
    End if.
    Return call second with true.
End function.
Function second using flag.
    Return call first with flag.
End function.
Call serve from web with (list of (call first with false), (call first with true)), 0."#;
    let project = compile(SourceFile::new(0, "recursive.hydro", source.into()));
    assert_eq!(project.compilation.unwrap_err()[0].code, "H2204");
}

#[test]
fn unresolved_recursion_keeps_independent_diagnostics() {
    let source = r#"Use "std:SwiftAPI" as web.
Function repeat.
    Return call repeat.
End function.
Function home using request.
    Return "ok".
End function.
Let unused be call repeat.
Let route be call route from web with "GET", "/", home.
Call serve from web with (list of route, route), 0."#;
    let project = compile(SourceFile::new(0, "cycle.hydro", source.into()));
    assert_eq!(project.compilation.unwrap_err()[0].code, "H2204");
}

#[test]
fn service_depth_is_independent_of_registration_order() {
    let mut source = String::from(
        "Use \"std:SwiftAPI\" as web.\nFunction factory using context.\nReturn nothing.\nEnd function.\n",
    );
    let mut names = Vec::new();
    for index in 0..33 {
        let deps = if index == 0 {
            "empty list".into()
        } else {
            format!("(list of \"s{}\")", index - 1)
        };
        source.push_str(&format!("Let service{index} be new Service from web with \"s{index}\", \"request\", {deps}, (call callback from web with factory), nothing.\n"));
        names.push(format!("service{index}"));
    }
    source.push_str(&format!(
        "Call serve from web with (list of {}), 0.",
        names.join(", ")
    ));
    let result = compile(SourceFile::new(0, "depth.hydro", source));
    assert_eq!(result.compilation.unwrap_err()[0].code, "H2208");
}

#[test]
fn literal_iteration_and_condition_preserve_registration_facts() {
    let source = r#"Use "std:SwiftAPI" as web.
Function handler using request.
    Return "ok".
End function.
Function routes using flag.
    Let items be empty list.
    For each prefix in (list of "/v1", "/v2").
        If flag is equal to true.
            Let route be call route from web with "GET", "/item", handler.
            Set items to call append with items, (new Group from web with prefix, "items", (list of route)).
        End if.
    End for.
    Return items.
End function.
Let base be call route from web with "GET", "/v2/item", handler.
Call serve from web with (list of base, (call routes with true)), 0."#;
    let check = |s: String| compile(SourceFile::new(0, "branches.hydro", s)).compilation;
    assert_eq!(check(source.into()).unwrap_err()[0].code, "H2204");
    assert!(check(source.replace("routes with true", "routes with false")).is_ok());
    assert!(check(source.replace("routes with true", "routes with (call input)")).is_ok());
}
