use std::collections::HashMap;
use std::time::Duration;

use super::launch::{CHOSE_RENDERER, Launch};
use super::worker::{COMPACTED, MOST_BEHIND, Unwritten};
use super::*;
use crate::palette;
use crate::pty::Pty;

#[test]
fn replies_stop_piling_up_for_a_program_that_does_not_read() {
    let mut unwritten = Unwritten::default();
    for _ in 0..1_000_000 {
        unwritten.reply(b"\x1b[24;80R");
    }
    assert!(unwritten.waiting().len() < MOST_BEHIND + 16);
    // What is typed still goes through past them.
    unwritten.input(b"typed");
    assert!(unwritten.waiting().ends_with(b"typed"));
}

#[test]
fn input_stays_in_order_however_it_is_written() {
    let mut unwritten = Unwritten::default();
    let sent: Vec<u8> = (0..4 * COMPACTED).map(|at| at as u8).collect();
    unwritten.input(&sent);
    let mut received = Vec::new();
    for take in (1..).map(|round| 1 + round * 7919 % 65536) {
        if unwritten.is_empty() {
            break;
        }
        let waiting = unwritten.waiting();
        let take = take.min(waiting.len());
        received.extend_from_slice(&waiting[..take]);
        unwritten.wrote(take);
    }
    assert_eq!(received, sent);
    assert_eq!(unwritten.bytes, [] as [u8; 0]);
}

#[test]
fn a_terminal_is_never_larger_than_memory_allows() {
    let asked = Size {
        columns: u16::MAX,
        lines: u16::MAX,
        cell_width: 8,
        cell_height: 16,
    };
    let size = fitted(asked);
    assert_eq!((size.columns, size.lines), (MOST_COLUMNS, MOST_LINES));
    let size = fitted(Size {
        columns: 0,
        lines: 0,
        ..asked
    });
    assert_eq!((size.columns, size.lines), (2, 1));
}

#[test]
fn what_a_program_wrote_before_it_exited_is_all_read_however_long_that_takes() {
    // Filling a large screen for each of three bytes takes each read past a round's time.
    let script = r"i=0; while [ $i -lt 3000 ]; do printf '\033#8'; i=$((i+1)); done; printf end";
    let size = Size {
        columns: 400,
        lines: 100,
        cell_width: 8,
        cell_height: 16,
    };
    let mut program = std::process::Command::new("sh");
    program.args(["-c", script]);
    let pty = Pty::spawn(program, size).expect("sh starts");
    let ended = pty::wait_readable(&[pty.exited()], Some(Duration::from_secs(20)));
    assert_eq!(ended.expect("poll works"), [true]);
    let (events, _heard) = mpsc::channel();
    let (_orders, received) = mpsc::channel();
    let (_wake, woken) = UnixStream::pair().expect("a socket pair");
    let emulator = Emulator {
        id: TerminalId(1),
        size,
        options: caret_term::Options::default(),
        palette: palette::fallback(),
        events,
    };
    let mut worker = emulator.worker(Some(pty), received, woken);
    worker.exited();
    let shown: String = worker.term.screen().row(0).cells[..3]
        .iter()
        .map(|cell| cell.c)
        .collect();
    assert_eq!(shown, "end");
}

#[test]
fn a_crashed_terminal_tells_the_server() {
    let (events, inputs) = mpsc::channel();
    let id = TerminalId(5);
    guarded(id, &events, || {});
    assert!(inputs.try_recv().is_err());
    std::thread::spawn(move || guarded(id, &events, || panic!("on purpose")))
        .join()
        .expect("the panic stays in the guard");
    assert!(matches!(
        inputs.try_recv(),
        Ok(Input::Terminal(TerminalId(5), Event::Crashed(_)))
    ));
}

fn command(env: &[(&str, &str)]) -> Command {
    Command {
        env: env
            .iter()
            .map(|&(name, value)| (name.to_owned(), value.to_owned()))
            .collect(),
        ..Command::default()
    }
}

#[test]
fn the_environment_is_the_command_lines_without_other_terminals() {
    let command = command(&[
        ("EDITOR", "vi"),
        ("TMUX", "/tmp/tmux-1000/default,1,0"),
        ("VTE_VERSION", "7800"),
        ("TERM", "screen"),
        ("USER", "someone"),
        ("HOME", "/home/someone"),
        ("SHELL", "/bin/zsh"),
    ]);
    let env = Launch(&command).environment();
    assert_eq!(env.get("EDITOR").map(String::as_str), Some("vi"));
    assert_eq!(env.get("TERM").map(String::as_str), Some("xterm-256color"));
    assert!(!env.contains_key("TMUX"));
    assert!(!env.contains_key("VTE_VERSION"));
    assert_eq!(Launch(&command).program(), "/bin/zsh");
}

#[test]
fn the_renderer_caret_chose_is_not_passed_on() {
    let chosen = command(&[("GSK_RENDERER", "gl"), (CHOSE_RENDERER, "1")]);
    let env = Launch(&chosen).environment();
    assert!(!env.contains_key("GSK_RENDERER"));
    assert!(!env.contains_key(CHOSE_RENDERER));
    let own = command(&[("GSK_RENDERER", "vulkan")]);
    assert_eq!(
        Launch(&own)
            .environment()
            .get("GSK_RENDERER")
            .map(String::as_str),
        Some("vulkan")
    );
}

#[test]
fn a_program_is_looked_for_in_the_path_it_will_run_with() {
    let default = Command::default();
    let command = Launch(&default);
    let path = HashMap::from([("PATH".to_owned(), "/usr/bin:/bin".to_owned())]);
    assert!(command.check("sh", &path).is_ok());
    assert!(command.check("/bin/sh", &HashMap::new()).is_ok());
    assert!(command.check("no-such-program", &path).is_err());
    let nowhere = HashMap::from([("PATH".to_owned(), "/nonexistent".to_owned())]);
    assert!(command.check("sh", &nowhere).is_err());
}

#[test]
fn command_line_reads_within_limit_and_rejects_oversized_input() {
    let parsed = read_command_line(io::Cursor::new(b"vim\0-u\0NONE\0"), MAX_CMDLINE_BYTES);
    assert_eq!(parsed, ["vim", "-u", "NONE"]);

    let exact = vec![b'x'; MAX_CMDLINE_BYTES as usize];
    let parsed_exact = read_command_line(io::Cursor::new(&exact), MAX_CMDLINE_BYTES);
    assert_eq!(parsed_exact.len(), 1);
    assert_eq!(parsed_exact[0].len(), MAX_CMDLINE_BYTES as usize);

    let over = vec![b'x'; (MAX_CMDLINE_BYTES as usize) + 1];
    assert_eq!(
        read_command_line(io::Cursor::new(&over), MAX_CMDLINE_BYTES),
        [] as [String; 0]
    );
    assert_eq!(
        read_command_line(io::repeat(b'a'), MAX_CMDLINE_BYTES),
        [] as [String; 0]
    );
    assert_ne!(command_line(std::process::id()), [] as [String; 0]);
}

#[test]
fn shells_cache_reuses_parsed_entries_until_file_changes() {
    let path = std::env::temp_dir().join(format!("caret-shells-test-{}.txt", std::process::id()));
    std::fs::write(&path, "# valid login shells\n/bin/sh\n/usr/bin/bash\n\n").unwrap();
    let initial_mtime = std::fs::metadata(&path).unwrap().modified().unwrap();

    let mut cache = ShellsCache::default();
    assert!(cache.refresh(&path));
    assert!(cache.contains(&path, "sh"));
    assert!(cache.contains(&path, "bash"));
    assert!(!cache.contains(&path, ""));
    assert!(!cache.contains(&path, "fish"));
    assert!(!cache.refresh(&path), "unchanged mtime must hit cache");

    std::fs::write(&path, "/bin/sh\n/usr/bin/fish\n").unwrap();
    let updated = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    updated
        .set_modified(initial_mtime + Duration::from_secs(2))
        .unwrap();

    assert!(cache.refresh(&path), "changed mtime must reload shells");
    assert!(cache.contains(&path, "fish"));
    assert!(!cache.contains(&path, "bash"));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn shells_cache_rejects_oversized_file_and_fifo_without_blocking() {
    let pid = std::process::id();
    let oversized = std::env::temp_dir().join(format!("caret-shells-huge-{pid}.txt"));
    let prefix = "/bin/sh\n/usr/bin/bash\n# ";
    let mut raw = String::with_capacity(64 * 1024 + 32);
    raw.push_str(prefix);
    raw.extend(std::iter::repeat_n('x', 64 * 1024 + 16));
    std::fs::write(&oversized, raw).unwrap();

    let mut cache = ShellsCache::default();
    let found = cache.contains(&oversized, "bash");
    let _ = std::fs::remove_file(&oversized);
    assert!(!found, "oversized shells file must be rejected");

    let fifo = std::env::temp_dir().join(format!("caret-shells-fifo-{pid}"));
    let _ = std::fs::remove_file(&fifo);
    let status = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(status.success(), "mkfifo failed");

    let (tx, rx) = mpsc::channel();
    let fifo_for_thread = fifo.clone();
    let handle = std::thread::spawn(move || {
        let mut fifo_cache = ShellsCache::default();
        let _ = tx.send(fifo_cache.contains(&fifo_for_thread, "sh"));
    });
    if let Ok(hit) = rx.recv_timeout(Duration::from_millis(500)) {
        handle.join().unwrap();
        let _ = std::fs::remove_file(&fifo);
        assert!(!hit, "FIFO shells path must return false");
    } else {
        drop(std::fs::OpenOptions::new().write(true).open(&fifo));
        let _ = handle.join();
        let _ = std::fs::remove_file(&fifo);
        panic!("ShellsCache::contains blocked on FIFO");
    }
}

#[test]
fn read_proc_text_rejects_oversized_and_fifo_files() {
    let pid = std::process::id();
    let oversized = std::env::temp_dir().join(format!("caret-proc-huge-{pid}.txt"));
    std::fs::write(&oversized, "a".repeat(16 * 1024 + 1)).unwrap();
    let read = read_proc_text(&oversized);
    let _ = std::fs::remove_file(&oversized);
    assert!(read.is_none(), "oversized proc text must be rejected");

    let fifo = std::env::temp_dir().join(format!("caret-proc-fifo-{pid}"));
    let _ = std::fs::remove_file(&fifo);
    let status = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(status.success(), "mkfifo failed");

    let (tx, rx) = mpsc::channel();
    let fifo_for_thread = fifo.clone();
    let handle = std::thread::spawn(move || {
        let _ = tx.send(read_proc_text(&fifo_for_thread));
    });
    if let Ok(result) = rx.recv_timeout(Duration::from_millis(500)) {
        handle.join().unwrap();
        let _ = std::fs::remove_file(&fifo);
        assert!(result.is_none(), "FIFO proc path must return None");
    } else {
        drop(std::fs::OpenOptions::new().write(true).open(&fifo));
        let _ = handle.join();
        let _ = std::fs::remove_file(&fifo);
        panic!("read_proc_text blocked on FIFO");
    }
}
