use std::io::{Read as _, Write as _};

use super::*;

fn size() -> Size {
    Size {
        columns: 80,
        lines: 24,
        cell_width: 8,
        cell_height: 16,
    }
}

/// What `pty`'s program writes before it exits.
fn output(pty: &mut Pty) -> String {
    let mut output = Vec::new();
    let mut buffer = [0; 4096];
    loop {
        let ready = wait_readable(&[pty.controller.as_fd()], Some(Duration::from_secs(5)));
        assert_eq!(ready.expect("poll works"), [true]);
        match pty.controller.read(&mut buffer) {
            Ok(count) if count > 0 => output.extend_from_slice(&buffer[..count]),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
            _ => return String::from_utf8_lossy(&output).into_owned(),
        }
    }
}

#[test]
fn a_program_starts_with_the_limit_the_server_was_started_with() {
    let mut before = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    #[expect(unsafe_code, reason = "getrlimit through libc")]
    // SAFETY: the pointer is to a live rlimit, which the call fills in.
    unsafe {
        libc::getrlimit(libc::RLIMIT_NOFILE, &raw mut before);
    }
    raise_descriptor_limit();
    let mut shell = Command::new("sh");
    shell.args(["-c", "ulimit -n"]);
    let mut pty = Pty::spawn(shell, size()).expect("sh starts");
    let told = output(&mut pty);
    assert_eq!(told.trim(), before.rlim_cur.to_string());
}

#[test]
fn a_program_has_a_named_terminal_of_the_right_size_that_it_controls() {
    let mut shell = Command::new("sh");
    shell.args(["-c", "tty; stty size; test -r /dev/tty && echo controlling"]);
    let mut pty = Pty::spawn(shell, size()).expect("sh starts");
    let told = output(&mut pty);
    assert!(told.contains("/dev/pts/"), "{told}");
    assert!(told.contains("24 80"), "{told}");
    assert!(told.contains("controlling"), "{told}");
}

#[test]
#[expect(unsafe_code, reason = "signal through libc")]
fn ctrl_c_stops_a_program_when_the_server_ignores_the_signal() {
    // SAFETY: SIG_IGN holds no handler, and nothing else in these tests relies on SIGINT.
    unsafe { libc::signal(libc::SIGINT, libc::SIG_IGN) };
    let size = Size {
        columns: 80,
        lines: 24,
        cell_width: 8,
        cell_height: 16,
    };
    let mut pty = Pty::spawn(Command::new("cat"), size).expect("cat starts");
    // SAFETY: SIG_DFL holds no handler.
    unsafe { libc::signal(libc::SIGINT, libc::SIG_DFL) };
    pty.controller
        .write_all(b"\x03")
        .expect("the terminal takes input");
    let ready = wait_readable(&[pty.exited()], Some(Duration::from_secs(5)));
    assert_eq!(ready.expect("poll works"), [true]);
    let status = pty.status().expect("cat has exited");
    assert_eq!(status.signal(), Some(libc::SIGINT));
}

#[test]
fn pty_wait_reaps_exited_child_with_exit_code() {
    let mut shell = Command::new("sh");
    shell.args(["-c", "exit 7"]);
    let pty = Pty::spawn(shell, size()).expect("sh starts");
    let ready = wait_readable(&[pty.exited()], Some(Duration::from_secs(5)));
    assert_eq!(ready.expect("poll works"), [true]);
    let status = pty.wait().expect("reaps exited child");
    assert_eq!(status.code(), Some(7));
}
