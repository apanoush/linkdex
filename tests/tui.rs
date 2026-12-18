use std::process::Command;

#[test]
fn tui_refuses_non_interactive_stdout() {
    let out = Command::new(env!("CARGO_BIN_EXE_linkdex"))
        .arg("tui")
        .output()
        .unwrap();

    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("requires an interactive terminal"));
    assert!(stderr.contains("stdout is not a TTY"));
}
