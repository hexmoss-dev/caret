use clap::CommandFactory;
use clap::error::ErrorKind;

use super::*;

fn parsed(line: &[&str]) -> Result<Cli, clap::Error> {
    Cli::try_parse_from(std::iter::once(&"caret").chain(line))
}

fn started(line: &[&str]) -> Start {
    match parsed(line).map(Cli::parsed) {
        Ok(Err(start)) => start,
        other => panic!("{line:?} gave {other:?}"),
    }
}

#[test]
fn the_command_line_is_well_formed() {
    Cli::command().debug_assert();
}

#[test]
fn a_command_is_the_rest_of_the_line_after_e_x_or_its_first_word() {
    assert_eq!(
        started(&["-e", "htop", "-d", "5"]).command,
        ["htop", "-d", "5"]
    );
    assert_eq!(started(&["-x", "ls", "-e"]).command, ["ls", "-e"]);
    assert_eq!(started(&["--", "vim", "--help"]).command, ["vim", "--help"]);
    assert_eq!(started(&["top", "-w"]).command, ["top", "-w"]);
    assert_eq!(
        started(&["-w", "/tmp", "-e", "top", "-w"]).command,
        ["top", "-w"]
    );
    assert_eq!(started(&[]).command.len(), 0);
}

#[test]
fn the_directory_is_given_in_any_of_the_usual_ways() {
    let directory = Some(PathBuf::from("/tmp"));
    for line in [
        &["-w", "/tmp"][..],
        &["-w/tmp"],
        &["--working-directory", "/tmp"],
        &["--working-directory=/tmp"],
    ] {
        assert_eq!(started(line).directory, directory, "{line:?}");
    }
}

#[test]
fn options_take_their_values_in_both_forms() {
    for line in [&["--profile", "work"][..], &["--profile=work"]] {
        assert_eq!(started(line).profile.as_deref(), Some("work"), "{line:?}");
    }
    for line in [&["--preset", "dev"][..], &["--preset=dev"]] {
        assert_eq!(started(line).preset.as_deref(), Some("dev"), "{line:?}");
    }
}

#[test]
fn options_that_end_or_attach() {
    for line in [&["--version"][..], &["-V"]] {
        let error = parsed(line).expect_err("it prints the version");
        assert_eq!(error.kind(), ErrorKind::DisplayVersion);
    }
    for line in [&["-h"][..], &["--help"], &["session", "-h"]] {
        let error = parsed(line).expect_err("it prints help");
        assert_eq!(error.kind(), ErrorKind::DisplayHelp, "{line:?}");
    }
    assert_eq!(started(&["--attach"]).attach, Attach::Detached);
    assert_eq!(
        started(&["--session", "4"]).attach,
        Attach::Session(SessionId(4))
    );
}

#[test]
fn a_wrong_line_is_a_usage_error() {
    for line in [
        &["--frobnicate"][..],
        &["--profile"],
        &["-w"],
        &["--preset", "dev", "--attach"],
        &["--preset", "dev", "--session", "4"],
        &["session", "extra"],
        &["session", "close", "a", "b"],
        &["session", "rename"],
        &["session", "rename", "a", "b", "c"],
        &["session", "attach", "a", "b"],
        &["completions", "tcsh"],
    ] {
        let error = parsed(line).expect_err("a usage error");
        assert_eq!(error.exit_code(), 2, "{line:?}");
    }
}

#[test]
fn a_program_called_like_an_old_command_is_only_a_program() {
    assert_eq!(started(&["sessions"]).command, ["sessions"]);
    assert_eq!(started(&["attach", "x"]).command, ["attach", "x"]);
    assert_eq!(started(&["-e", "session"]).command, ["session"]);
}

#[test]
fn detached_error_displays_connection_closure() {
    assert_eq!(
        DetachedError::Closed.to_string(),
        "the server closed the connection"
    );
}
