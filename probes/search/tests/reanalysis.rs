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

#[cfg(porygon_leaf)]
#[test]
fn direct_receipt_binds_assignment_and_seed() {
    use std::{fs,path::Path};

    let bin = env!("CARGO_BIN_EXE_porygon-search");
    let block = Command::new(bin).args(["distill","series","play","smoke","0"]).output().unwrap();
    assert!(block.status.success(),"{}",String::from_utf8_lossy(&block.stderr));
    let rows = String::from_utf8(block.stdout).unwrap().lines().map(String::from).collect::<Vec<_>>();
    assert_eq!(rows.len(),8);
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp");
    fs::create_dir_all(&scratch).unwrap();
    let dir = scratch.join(format!("direct-test-{}",std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("smoke-00.tsv");
    let verify = |lines: &[String]| {
        fs::write(&path,lines.join("\n")+"\n").unwrap();
        let output = Command::new(bin).args(["distill","series","verify","smoke"]).arg(&dir).output().unwrap();
        output.status.code()
    };
    assert_eq!(verify(&rows),Some(0));
    for i in [1,2] {
        let mut changed = rows.clone();
        changed.swap(0,i);
        assert_eq!(verify(&changed),Some(1));
    }
    let mut changed = rows;
    changed[0].push_str("\textra");
    assert_eq!(verify(&changed),Some(1));
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}
