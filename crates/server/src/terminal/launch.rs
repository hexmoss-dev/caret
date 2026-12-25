//! Starting a terminal's program: environment cleanup, PATH lookup, and spawning.

use std::collections::HashMap;
use std::ffi::{CStr, OsStr};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, mpsc};
use std::time::Duration;

use caret_protocol::Command;

use super::{Emulator, Event, Order, Started};
use crate::pty::Pty;
use crate::server::Input;

/// Set beside `GSK_RENDERER` when the window chose GTK's renderer itself, so that the
/// programs it starts get neither.
pub(super) const CHOSE_RENDERER: &str = "CARET_CHOSE_GSK_RENDERER";

/// Variables that describe the terminal a command line was typed in, or a multiplexer
/// running in it, and would mislead programs in this one.
const FOREIGN: [&str; 26] = [
    "ALACRITTY_LOG",
    "ALACRITTY_SOCKET",
    "ALACRITTY_WINDOW_ID",
    "COLUMNS",
    "DESKTOP_STARTUP_ID",
    "GNOME_TERMINAL_SCREEN",
    "GNOME_TERMINAL_SERVICE",
    "KITTY_PID",
    "KITTY_PUBLIC_KEY",
    "KITTY_WINDOW_ID",
    "KONSOLE_DBUS_SERVICE",
    "KONSOLE_DBUS_SESSION",
    "KONSOLE_DBUS_WINDOW",
    "KONSOLE_VERSION",
    "LINES",
    "OLDPWD",
    "PTYXIS_VERSION",
    "PWD",
    "STY",
    "TMUX",
    "TMUX_PANE",
    "VTE_VERSION",
    "WEZTERM_PANE",
    "WEZTERM_UNIX_SOCKET",
    "WINDOWID",
    "XDG_ACTIVATION_TOKEN",
];

/// A terminal's thread until its program runs. Starting one looks for it and enters its
/// directory, which on a mount that has stopped answering takes as long as that does, so
/// it stays off the server's loop and every other terminal.
pub(super) struct Start {
    pub(super) command: Command,
    pub(super) emulator: Emulator,
    pub(super) started: Arc<OnceLock<Started>>,
}

impl Start {
    pub(super) fn run(self, orders: mpsc::Receiver<Order>, woken: UnixStream) {
        match self.program() {
            Ok(pty) => self.emulator.worker(Some(pty), orders, woken).run(),
            Err(error) => {
                // The system's words, without the number Rust adds to them.
                let error = error.to_string();
                let reason = error.split(" (os error").next().unwrap_or(&error);
                let told = format!("{}: {reason}", Launch(&self.command).program());
                let failed = Event::NotStarted(reason.to_owned());
                let _ = self
                    .emulator
                    .events
                    .send(Input::Terminal(self.emulator.id, failed));
                let mut worker = self.emulator.worker(None, orders, woken);
                worker.note(&told);
                worker.run();
            }
        }
    }

    fn program(&self) -> io::Result<Pty> {
        let launch = Launch(&self.command);
        let mut env = launch.environment();
        // How `caret attach` run in the terminal finds the window it is in.
        env.insert("CARET_TERMINAL".to_owned(), self.emulator.id.0.to_string());
        let program = launch.program();
        launch.check(&program, &env)?;
        let mut process = std::process::Command::new(&program);
        process
            .args(self.command.argv.iter().skip(1))
            .env_clear()
            .envs(&env);
        if let Some(directory) = launch.directory() {
            process.current_dir(directory);
        }
        let pty = Pty::spawn(process, self.emulator.size)?;
        let controller = match pty.controller.try_clone() {
            Ok(controller) => controller,
            Err(error) => {
                pty.hang_up(Duration::ZERO);
                return Err(error);
            }
        };
        let child = pty.id();
        let _ = self.started.set(Started { child, controller });
        Ok(pty)
    }
}

/// The account's entry in the password database: its name, home and shell.
#[expect(
    unsafe_code,
    reason = "getpwuid_r is the only way to the password database"
)]
fn account() -> Option<(String, String, String)> {
    let mut buffer = vec![0; 16 * 1024];
    // SAFETY: an all-zero passwd is a valid value for getpwuid_r to fill in.
    let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
    let mut found = std::ptr::null_mut();
    // SAFETY: every pointer is to memory of the given size that outlives the call.
    let status = unsafe {
        libc::getpwuid_r(
            libc::getuid(),
            &raw mut entry,
            buffer.as_mut_ptr(),
            buffer.len(),
            &raw mut found,
        )
    };
    if status != 0 || found.is_null() {
        return None;
    }
    let field = |pointer: *const libc::c_char| {
        (!pointer.is_null())
            .then(|| {
                // SAFETY: getpwuid_r left the entry's strings NUL-terminated in `buffer`,
                // which is still alive.
                unsafe { CStr::from_ptr(pointer) }
                    .to_str()
                    .ok()
                    .map(str::to_owned)
            })
            .flatten()
    };
    Some((
        field(entry.pw_name)?,
        field(entry.pw_dir)?,
        field(entry.pw_shell)?,
    ))
}

/// What to run, read from a client's command.
pub(super) struct Launch<'a>(pub(super) &'a Command);

impl Launch<'_> {
    fn directory(&self) -> Option<PathBuf> {
        let directory = self.0.directory.as_ref()?;
        Some(PathBuf::from(OsStr::from_bytes(&directory.0)))
    }

    /// The environment the program gets, whole.
    pub(super) fn environment(&self) -> HashMap<String, String> {
        let mut env: HashMap<String, String> = if self.0.env.is_empty() {
            std::env::vars_os()
                .filter_map(|(name, value)| {
                    Some((name.into_string().ok()?, value.into_string().ok()?))
                })
                .collect()
        } else {
            self.0.env.iter().cloned().collect()
        };
        env.retain(|name, _| !FOREIGN.contains(&name.as_str()));
        if env.remove(CHOSE_RENDERER).is_some() {
            env.remove("GSK_RENDERER");
        }
        if !["USER", "HOME", "SHELL"]
            .iter()
            .all(|name| env.contains_key(*name))
            && let Some((user, home, shell)) = account()
        {
            env.entry("USER".to_owned()).or_insert(user);
            env.entry("HOME".to_owned()).or_insert(home);
            env.entry("SHELL".to_owned()).or_insert(shell);
        }
        env.extend(
            [
                ("TERM", "xterm-256color"),
                ("COLORTERM", "truecolor"),
                ("TERM_PROGRAM", "caret"),
                ("TERM_PROGRAM_VERSION", crate::VERSION),
            ]
            .map(|(name, value)| (name.to_owned(), value.to_owned())),
        );
        env
    }

    /// The program to run: the one named, or the user's shell.
    pub(super) fn program(&self) -> String {
        let shell = || {
            self.0
                .env
                .iter()
                .find(|(name, _)| name == "SHELL")
                .map(|(_, value)| value.clone())
                .or_else(|| std::env::var("SHELL").ok())
                .or_else(|| account().map(|(_, _, shell)| shell))
        };
        self.0
            .argv
            .first()
            .cloned()
            .or_else(shell)
            .unwrap_or_else(|| "/bin/sh".to_owned())
    }

    /// Whether `program` can be run with `env`, found the way `env` finds it; the error
    /// is why not.
    pub(super) fn check(&self, program: &str, env: &HashMap<String, String>) -> io::Result<()> {
        let runnable = |path: &Path| {
            path.metadata().is_ok_and(|metadata| {
                metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
            })
        };
        let found = if program.contains('/') {
            let path = Path::new(program);
            match self.directory() {
                Some(directory) if path.is_relative() => runnable(&directory.join(path)),
                _ => runnable(path),
            }
        } else {
            env.get("PATH")
                .map_or("/usr/local/bin:/usr/bin:/bin", String::as_str)
                .split(':')
                .filter(|directory| !directory.is_empty())
                .any(|directory| runnable(&Path::new(directory).join(program)))
        };
        if found {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(libc::ENOENT))
        }
    }
}
