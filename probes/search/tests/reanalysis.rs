use std::{io::{BufRead, BufReader}, os::unix::process::ExitStatusExt, process::{Command, Stdio}};

#[test]
fn reject_cross_window_range_without_a_header() {
    let output = Command::new(env!("CARGO_BIN_EXE_porygon-search"))
        .args(["reanalyze", "360448127", "2"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
}

#[test]
fn interrupt_during_first_search_discards_block() {
    for (name,signal) in [("-INT",libc::SIGINT), ("-TERM",libc::SIGTERM)] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_porygon-search"))
            .args(["reanalyze", "360448000", "2"])
            .stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let mut log = BufReader::new(child.stderr.take().unwrap());
        assert_ne!(log.read_line(&mut String::new()).unwrap(), 0);
        assert!(Command::new("kill").arg(name).arg(child.id().to_string()).status().unwrap().success());
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.signal(), Some(signal));
        assert!(output.stdout.is_empty());
        assert!(log.lines().any(|line| line.unwrap().starts_with("interrupted,")));
    }
}
