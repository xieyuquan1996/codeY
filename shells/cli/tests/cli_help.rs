use std::process::Command;

#[test]
fn help_mentions_run_and_resume() {
    let output = Command::new(env!("CARGO_BIN_EXE_codey"))
        .arg("--help")
        .output()
        .expect("failed to run codey --help");

    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).expect("stdout should be utf8");
    assert!(stdout.contains("Usage"));
    assert!(stdout.contains("run"));
    assert!(stdout.contains("resume"));
}
