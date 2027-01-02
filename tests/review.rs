use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};
#[test]
#[ignore = "native ABI 4 gate"]
fn compiled_review_program_uses_live_input_without_source() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.hydro");
    let library = dir.path().join("algorithms.hydro");
    fs::write(&source, include_str!("../examples/review/main.hydro")).unwrap();
    fs::write(
        &library,
        include_str!("../examples/review/algorithms.hydro"),
    )
    .unwrap();
    let executable = dir.path().join("review.exe");
    let built = Command::new(env!("CARGO_BIN_EXE_hydro"))
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    fs::remove_file(source).unwrap();
    fs::remove_file(library).unwrap();
    for (input, expected) in [
        ("1\n", "Elapsed: 18\nLate jobs: 4\nWeighted delay: 71"),
        ("2\n", "Elapsed: 9\nLate jobs: 1\nWeighted delay: 10"),
        ("invalid\n", "Recovered input error: NumberError"),
    ] {
        let mut child = Command::new(&executable)
            .env_clear()
            .current_dir(dir.path())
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
        let out = child.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(text.contains(expected), "{text}");
        assert!(text.contains("Route distance: 20\nRoute vertices: [0, 2, 5, 4]"));
        assert!(text.contains("Unreachable\nRoute distance: 3"));
        assert!(text.contains("\n21\nOriginal first job: Compile assets"));
    }
}
