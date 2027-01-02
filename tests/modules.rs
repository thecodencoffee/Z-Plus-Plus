use std::{fs, process::Command};
fn check(root: &str, module: &str) -> hydrogen::project::Project {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("helper.z"), module).unwrap();
    let path = dir.path().join("root.z");
    fs::write(&path, root).unwrap();
    hydrogen::project::compile(hydrogen::source::SourceFile::new(0, path, root.into()))
}
#[test]
fn module_visibility_cycles_and_invalid_programs() {
    for (root, module) in [
        (
            "Use \"helper.z\" as h.\nCall hidden from h.",
            "Function hidden.\nReturn 1.\nEnd function.",
        ),
        ("Use \"helper.z\" as h.", "Use \"root.z\" as cycle."),
        ("Use \"missing.z\" as h.", ""),
        ("Use \"helper.z\" as h.", "If true.\nReturn 1.\nEnd if."),
        ("Use \"helper.z\" as h.", "Export missing."),
        ("Use \"helper.z\" as h.\nUse \"helper.z\" as h.", ""),
        ("Function length.\nReturn 0.\nEnd function.", ""),
    ] {
        assert!(check(root, module).compilation.is_err(), "{root}\n{module}");
    }
}
#[test]
fn imported_errors_preserve_source_identity() {
    let project = check(
        "Use \"helper.z\" as h.",
        "Function sample.\nPrint missing.\nEnd function.",
    );
    let errors = project.compilation.unwrap_err();
    assert_eq!(errors[0].span.source, 1);
    assert_eq!(project.sources[1].position(errors[0].span.start).0, 1);
}
#[test]
#[ignore = "native ABI 3 gate"]
fn diamond_import_initializes_once_and_names_are_local() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("base.z"),"Print \"initialized\".\nExport invented.\nFunction initializer.\nReturn 0.\nEnd function.\nFunction invented using x.\nReturn x * x + 3.\nEnd function.").unwrap();
    for alias in ["left", "right"] {
        fs::write(dir.path().join(format!("{alias}.z")),"Use \"base.z\" as implementation.\nExport calculate.\nFunction calculate using n.\nReturn call invented from implementation with n.\nEnd function.").unwrap();
    }
    let root = dir.path().join("main.z");
    fs::write(&root,"Use \"left.z\" as a.\nUse \"right.z\" as b.\nPrint (call calculate from a with 4) + (call calculate from b with 5).").unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_hydrogen"))
        .arg(root)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"initialized\n47\n");
}

#[test]
fn repeated_imports_keep_export_spans_after_linking() {
    let project = check(
        "Use \"helper.z\" as a.\nUse \"helper.z\" as b.\nPrint (call value from a) + (call value from b).",
        "Export value.\nFunction value.\nReturn 42.\nEnd function.",
    );
    assert_eq!(project.sources.len(), 2);
    let compilation = project.compilation.unwrap();
    let exports: Vec<_> = compilation
        .hir
        .bindings
        .iter()
        .filter(|binding| matches!(binding.kind, hydrogen::semantic::BindingKind::Export))
        .collect();
    assert_eq!(exports.len(), 1);
    let export = exports[0];
    assert_eq!(export.span.source, 1);
    assert_eq!(export.declaration.source, 1);
    assert_eq!(
        &project.sources[1].text[export.span.start..export.span.end],
        "Export value."
    );
}
