use std::process::Command;

#[test]
fn an_unknown_argument_prints_the_usage_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("fixture");
    for args in [
        vec!["build-500k-fixture", "--out", out.to_str().unwrap()],
        vec!["build-500k-fixture", "--verbose"],
        vec![],
    ] {
        let run = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args(&args)
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert_eq!(run.status.code(), Some(2), "{args:?}");
        let error = String::from_utf8(run.stderr).unwrap();
        assert!(
            error.contains("usage: cargo xtask build-500k-fixture"),
            "{error}"
        );
        assert!(run.stdout.is_empty());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
