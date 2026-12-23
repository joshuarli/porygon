//! The executable as a shell sees it: its output, exit status and signals.

use std::io::BufRead;
use std::io::BufReader;
use std::io::Read;
use std::io::Write;
use std::net::TcpStream;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::Child;
use std::process::Command;
use std::process::ExitStatus;
use std::process::Stdio;
use std::time::Duration;
use std::time::Instant;

const PROGRAM: &str = env!("CARGO_BIN_EXE_porygon-play");

struct Running {
    child: Child,
    address: String,
}

impl Running {
    fn start(name: &str) -> Self {
        Self::start_with(name, Stdio::piped())
    }

    fn start_with(name: &str, errors: Stdio) -> Self {
        let records = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
        let mut child = Command::new(PROGRAM)
            .args(["--no-open", "--agent=random", "--records"])
            .arg(records)
            .stdout(Stdio::piped())
            .stderr(errors)
            .spawn()
            .expect("the program starts");
        let mut line = String::new();
        BufReader::new(child.stdout.take().expect("piped output")).read_line(&mut line).expect("a line");
        let address = line.trim().strip_prefix("Porygon Play: http://").expect("the URL").trim_end_matches('/').to_owned();
        Self { child, address }
    }

    fn signal(&self, name: &str) {
        let sent = Command::new("kill").args([name, &self.child.id().to_string()]).status().expect("kill runs");
        assert!(sent.success());
    }

    fn wait(&mut self) -> (ExitStatus, String) {
        let mut errors = String::new();
        self.child.stderr.take().expect("piped errors").read_to_string(&mut errors).expect("text");
        (self.child.wait().expect("an exit status"), errors)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn a_signal_stops_the_service_and_is_the_cause_of_death() {
    for (name, number) in [("-HUP", 1), ("-INT", 2), ("-TERM", 15)] {
        let mut running = Running::start(&format!("signal{name}"));
        let mut events = TcpStream::connect(&running.address).expect("a connection");
        write!(events, "GET /api/events HTTP/1.1\r\nHost: {}\r\n\r\n", running.address).expect("a request");
        events.read_exact(&mut [0; 12]).expect("an open event stream");
        running.signal(name);
        let (status, errors) = running.wait();
        assert_eq!((status.signal(), errors.trim()), (Some(number), "Stopping."));
        TcpStream::connect(&running.address).expect_err("nothing listens any more");
    }
}

/// Nobody reads the full stream, so the service hangs where it says that it is stopping.
#[test]
fn a_second_signal_kills_a_service_that_hangs_while_stopping() {
    let (mut unread, errors) = UnixStream::pair().expect("a socket pair");
    errors.set_nonblocking(true).expect("a socket mode");
    while (&errors).write(&[b'.'; 1024]).is_ok() {}
    while (&errors).write(b".").is_ok() {}
    errors.set_nonblocking(false).expect("a socket mode");
    let mut running = Running::start_with("second-signal", OwnedFd::from(errors).into());
    let start = Instant::now();
    let mut status = None;
    while status.is_none() && start.elapsed() < Duration::from_secs(20) {
        running.signal("-INT");
        status = running.child.try_wait().expect("a status");
    }
    assert_eq!(status.expect("a later signal ends it").signal(), Some(2));
    let mut written = String::new();
    unread.read_to_string(&mut written).expect("text");
    assert!(written.bytes().all(|byte| byte == b'.'), "it had not begun to clean up");
}

#[test]
fn a_mistake_is_reported_without_starting() {
    let run = |arguments: &[&str]| Command::new(PROGRAM).args(arguments).output().expect("the program runs");
    let usage = run(&["--sede", "4"]);
    assert_eq!(usage.status.code(), Some(2));
    assert!(usage.stdout.is_empty() && String::from_utf8_lossy(&usage.stderr).contains("--sede"));
    let running = Running::start("port");
    let port = running.address.rsplit(':').next().expect("a port");
    let taken = run(&["--no-open", "--port", port]);
    assert_eq!(taken.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&taken.stderr).contains(port));
}
