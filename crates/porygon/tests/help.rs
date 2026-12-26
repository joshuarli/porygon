use std::process::{Command, Output};

fn porygon(arg: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_porygon")).arg(arg).output().unwrap()
}

#[test]
fn help_goes_to_standard_output_and_names_the_maintainer() {
    for arg in ["-h", "--help"] {
        let output = porygon(arg);
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
        let help = String::from_utf8(output.stdout).unwrap();
        assert!(help.starts_with("usage: porygon "));
        assert!(help.contains("\nMaintained by Joshua Li: https://github.com/joshuarli/porygon\n"));
        assert!(help.ends_with("/.agents/instructions/owned-tools.md\n"));
    }
}

#[test]
fn a_wrong_command_fails_without_the_support_text() {
    let output = porygon("nope");
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.starts_with("porygon: usage: porygon ") && !error.contains("Maintained by"));
}
