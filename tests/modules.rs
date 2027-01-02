use std::{fs, process::Command};
fn check(root: &str, module: &str) -> hydro::project::Project {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("helper.hydro"), module).unwrap();
    let path = dir.path().join("root.hydro");
    fs::write(&path, root).unwrap();
    hydro::project::compile(hydro::source::SourceFile::new(0, path, root.into()))
}
#[test]
fn module_visibility_cycles_and_invalid_programs() {
    for (root, module) in [
        (
            "Use \"helper.hydro\" as h.\nCall hidden from h.",
            "Function hidden.\nReturn 1.\nEnd function.",
        ),
        ("Use \"helper.hydro\" as h.", "Use \"root.hydro\" as cycle."),
        ("Use \"missing.hydro\" as h.", ""),
        ("Use \"helper.hydro\" as h.", "If true.\nReturn 1.\nEnd if."),
        ("Use \"helper.hydro\" as h.", "Export missing."),
        ("Use \"helper.hydro\" as h.\nUse \"helper.hydro\" as h.", ""),
        ("Function length.\nReturn 0.\nEnd function.", ""),
    ] {
        assert!(check(root, module).compilation.is_err(), "{root}\n{module}");
    }
}
#[test]
fn imported_errors_preserve_source_identity() {
    let project = check(
        "Use \"helper.hydro\" as h.",
        "Function sample.\nPrint missing.\nEnd function.",
    );
    let errors = project.compilation.unwrap_err();
    assert_eq!(errors[0].span.source, 1);
    assert_eq!(project.sources[1].position(errors[0].span.start).0, 1);
}
#[test]
#[ignore = "native ABI 4 gate"]
fn diamond_import_initializes_once_and_names_are_local() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("base.hydro"),"Print \"initialized\".\nExport invented.\nFunction initializer.\nReturn 0.\nEnd function.\nFunction invented using x.\nReturn x * x + 3.\nEnd function.").unwrap();
    for alias in ["left", "right"] {
        fs::write(dir.path().join(format!("{alias}.hydro")),"Use \"base.hydro\" as implementation.\nExport calculate.\nFunction calculate using n.\nReturn call invented from implementation with n.\nEnd function.").unwrap();
    }
    let root = dir.path().join("main.hydro");
    fs::write(&root,"Use \"left.hydro\" as a.\nUse \"right.hydro\" as b.\nPrint (call calculate from a with 4) + (call calculate from b with 5).").unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_hydro"))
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
        "Use \"helper.hydro\" as a.\nUse \"helper.hydro\" as b.\nPrint (call value from a) + (call value from b).",
        "Export value.\nFunction value.\nReturn 42.\nEnd function.",
    );
    assert_eq!(project.sources.len(), 2);
    let compilation = project.compilation.unwrap();
    let exports: Vec<_> = compilation
        .hir
        .bindings
        .iter()
        .filter(|binding| matches!(binding.kind, hydro::semantic::BindingKind::Export))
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
