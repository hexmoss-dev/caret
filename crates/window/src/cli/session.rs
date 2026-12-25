//! `caret session`: what the session list does, from a shell.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::os::unix::ffi::OsStringExt as _;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::ExitCode;

use caret_protocol::{
    Answer, Bytes, Command, Message, Question, Request, SessionEntry, SessionId, Size, TerminalId,
};
use clap::{Args, Subcommand};
use clap_complete::ArgValueCandidates;

use super::completions::sessions as session_names;
use super::{json, lossy};
use crate::config::Config;

/// The first protocol version with what these commands ask beyond listing.
const SESSION_COMMANDS: u16 = 5;

/// The first protocol version with close protection on tabs.
const PROTECT_TABS: u16 = 7;

/// The first tab's size until something shows it.
const DETACHED_SIZE: Size = Size {
    columns: 80,
    lines: 24,
    cell_width: 0,
    cell_height: 0,
};

#[derive(Debug, Args)]
pub struct SessionCommand {
    /// Answer in JSON.
    #[arg(short, long, global = true)]
    json: bool,
    #[command(subcommand)]
    verb: Option<SessionVerb>,
}

#[derive(Debug, Subcommand)]
enum SessionVerb {
    /// Shows a session: in the window this runs in, or else in this terminal. Left out,
    /// the only detached one.
    Attach {
        #[arg(value_name = "SESSION", add = ArgValueCandidates::new(session_names))]
        session: Option<String>,
    },
    /// Starts a session with no window and prints its number.
    New {
        /// Its name.
        #[arg(long, value_name = "NAME")]
        name: Option<String>,
        /// Start in DIRECTORY.
        #[arg(
            short = 'w',
            long = "working-directory",
            value_name = "DIRECTORY",
            value_hint = clap::ValueHint::DirPath
        )]
        directory: Option<PathBuf>,
        /// The program its first tab runs, and its arguments; the shell when left out.
        #[arg(value_name = "COMMAND", trailing_var_arg = true)]
        command: Vec<OsString>,
    },
    /// Ends a session and all that runs in it, unless a program runs and --force is not
    /// given. Left out, the session this runs in.
    Close {
        #[arg(value_name = "SESSION", add = ArgValueCandidates::new(session_names))]
        session: Option<String>,
        /// Close it even with programs running.
        #[arg(long)]
        force: bool,
    },
    /// Names a session; an empty NAME takes its name away. SESSION left out, the session
    /// this runs in.
    Rename {
        #[arg(
            value_names = ["SESSION", "NAME"],
            num_args = 1..=2,
            required = true,
            add = ArgValueCandidates::new(session_names)
        )]
        words: Vec<String>,
    },
    /// Has every window showing a session let it go; it keeps running. Left out, the
    /// session this runs in.
    Detach {
        #[arg(value_name = "SESSION", add = ArgValueCandidates::new(session_names))]
        session: Option<String>,
    },
}

#[derive(Debug, thiserror::Error)]
enum SessionError {
    #[error(transparent)]
    Connect(#[from] caret_protocol::client::ConnectError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Text(#[from] crate::text::TextError),
    #[error("the server closed the connection")]
    Closed,
    #[error("this needs a newer server: end it, and it starts anew")]
    NeedsNewerServer,
    #[error("showing a session in this window needs a newer server")]
    ShowNeedsNewerServer,
    #[error("the server answered {0:?}")]
    UnexpectedAnswer(Box<Answer>),
    #[error("no session is called {0}")]
    NotFound(String),
    #[error("the server made no session")]
    NoSessionCreated,
    #[error("no session is detached")]
    NoneDetached,
    #[error("session {} has a protected tab: unprotect it before closing", session.0)]
    ProtectedTab { session: SessionId },
    #[error(
        "session {} has {count} protected tabs: unprotect them before closing",
        session.0
    )]
    ProtectedTabs { session: SessionId, count: usize },
    #[error("session {} runs {programs}: --force closes it anyway", session.0)]
    RunningPrograms {
        session: SessionId,
        programs: String,
    },
}

#[derive(Debug, thiserror::Error)]
enum UsageError {
    #[error("a session drawn in this terminal has no JSON to answer in")]
    NoJsonForTextAttach,
    #[error("name a session: this runs in none")]
    NoCurrentSession,
    #[error("name a session: several are detached")]
    MultipleDetached,
}

/// Why a command did not do what it was asked.
#[derive(Debug, thiserror::Error)]
enum Failure {
    /// The line does not say enough: exit status 2.
    #[error(transparent)]
    Usage(#[from] UsageError),
    #[error(transparent)]
    Failed(#[from] SessionError),
}

/// What a command leaves for the shell.
enum Done {
    /// Nothing to say.
    Quiet,
    Listed(Vec<SessionEntry>, BTreeSet<(SessionId, TerminalId)>),
    Started(SessionId),
}

pub fn run(command: SessionCommand) -> ExitCode {
    let json = command.json;
    match act(command) {
        Ok(done) => {
            print_done(&done, json);
            ExitCode::SUCCESS
        }
        Err(failure) => {
            let status = match &failure {
                Failure::Usage(_) => 2,
                Failure::Failed(_) => 1,
            };
            let text = failure.to_string();
            if json {
                println!("{}", json::error(&text));
            } else {
                eprintln!("caret: {text}");
            }
            ExitCode::from(status)
        }
    }
}

fn print_done(done: &Done, as_json: bool) {
    match (done, as_json) {
        (Done::Quiet, true) => println!("{}", json::ok(&[])),
        (Done::Quiet, false) => {}
        (Done::Listed(sessions, protected), true) => {
            println!("{}", json::ok(&[json::sessions(sessions, protected)]));
        }
        (Done::Listed(sessions, protected), false) => print!("{}", listing(sessions, protected)),
        (Done::Started(session), true) => {
            println!("{}", json::ok(&[format!("\"session\":{}", session.0)]));
        }
        (Done::Started(session), false) => println!("{}", session.0),
    }
}

fn attach_session(
    mut server: Server,
    session: Option<&str>,
    as_json: bool,
) -> Result<Done, Failure> {
    let session = server.attach_target(session)?;
    match own_terminal() {
        Some(terminal) => server.show_in_window(terminal, session)?,
        None if as_json => return Err(UsageError::NoJsonForTextAttach.into()),
        None => {
            drop(server);
            crate::text::run(session).map_err(SessionError::from)?;
        }
    }
    Ok(Done::Quiet)
}

fn close_session(mut server: Server, session: Option<&str>, force: bool) -> Result<Done, Failure> {
    let session = server.target(session)?;
    let protected = server
        .protected_tabs()?
        .into_iter()
        .filter(|&(listed, _)| listed == session)
        .count();
    if protected > 0 {
        let error = if protected == 1 {
            SessionError::ProtectedTab { session }
        } else {
            SessionError::ProtectedTabs {
                session,
                count: protected,
            }
        };
        return Err(error.into());
    }
    if !force {
        let running = server.programs(session)?;
        if !running.is_empty() {
            return Err(SessionError::RunningPrograms {
                session,
                programs: running.join(", "),
            }
            .into());
        }
    }
    server.finish(&Request::CloseSession { session })
}

fn rename_session(mut server: Server, words: &[String]) -> Result<Done, Failure> {
    let (session, name) = match words {
        [name] => (None, name),
        [session, name] => (Some(session.as_str()), name),
        _ => unreachable!("the line takes one or two words"),
    };
    let session = server.target(session)?;
    server.finish(&Request::NameSession {
        session,
        name: (!name.is_empty()).then(|| name.clone()),
    })
}

fn act(command: SessionCommand) -> Result<Done, Failure> {
    let as_json = command.json;
    let mut server = Server::connect()?;
    let Some(verb) = command.verb else {
        let protected = server.protected_tabs()?;
        let sessions = server.sessions()?;
        return Ok(Done::Listed(sessions, protected));
    };
    match verb {
        SessionVerb::Attach { session } => attach_session(server, session.as_deref(), as_json),
        SessionVerb::New {
            name,
            directory,
            command,
        } => Ok(Done::Started(server.start(name, directory, command)?)),
        SessionVerb::Close { session, force } => close_session(server, session.as_deref(), force),
        SessionVerb::Rename { words } => rename_session(server, &words),
        SessionVerb::Detach { session } => {
            let session = server.target(session.as_deref())?;
            server.needs_commands()?;
            server.finish(&Request::DetachEveryone { session })
        }
    }
}

struct Server {
    stream: UnixStream,
    version: u16,
    asked: u32,
}

impl Server {
    fn connect() -> Result<Self, SessionError> {
        let (stream, version) =
            caret_protocol::client::connect(crate::APP_ID, caret_protocol::NEWEST)?;
        Ok(Self {
            stream,
            version,
            asked: 0,
        })
    }

    fn send(&mut self, request: &Request) -> Result<(), SessionError> {
        caret_protocol::send(&mut self.stream, request).map_err(SessionError::from)
    }

    fn ask(&mut self, question: Question) -> Result<Answer, SessionError> {
        self.asked += 1;
        let id = self.asked;
        self.send(&Request::Ask { id, question })?;
        loop {
            match caret_protocol::receive::<Message>(&mut self.stream)? {
                Some(Message::Answer {
                    id: answered,
                    answer,
                }) if answered == id => {
                    return Ok(answer);
                }
                Some(_) => {}
                None => return Err(SessionError::Closed),
            }
        }
    }

    fn needs_commands(&self) -> Result<(), SessionError> {
        if self.version < SESSION_COMMANDS {
            return Err(SessionError::NeedsNewerServer);
        }
        Ok(())
    }

    /// Sends `request`, and waits until the server has carried it out, so that the next
    /// command of a script finds it done.
    fn finish(&mut self, request: &Request) -> Result<Done, Failure> {
        self.send(request)?;
        self.sessions()?;
        Ok(Done::Quiet)
    }

    fn sessions(&mut self) -> Result<Vec<SessionEntry>, SessionError> {
        let question = if self.version >= 2 {
            Question::SessionList
        } else {
            Question::Sessions
        };
        match self.ask(question)? {
            Answer::SessionList { sessions } => Ok(sessions),
            Answer::Sessions { sessions } => Ok(sessions
                .into_iter()
                .map(|info| SessionEntry {
                    session: info.session,
                    name: None,
                    color: None,
                    panes: u32::try_from(info.tabs.len()).unwrap_or(u32::MAX),
                    tabs: info.tabs,
                    clients: info.clients,
                })
                .collect()),
            other => Err(SessionError::UnexpectedAnswer(Box::new(other))),
        }
    }

    /// The session named, or else the one this runs in.
    fn target(&mut self, named: Option<&str>) -> Result<SessionId, Failure> {
        if let Some(named) = named {
            return Ok(find(&self.sessions()?, named)?);
        }
        let own = match own_terminal() {
            Some(terminal) if self.version >= SESSION_COMMANDS => {
                match self.ask(Question::SessionOf { terminal })? {
                    Answer::Session { session } => Some(session),
                    _ => None,
                }
            }
            _ => None,
        };
        own.ok_or(Failure::Usage(UsageError::NoCurrentSession))
    }

    /// The session named, or else the only detached one.
    fn attach_target(&mut self, named: Option<&str>) -> Result<SessionId, Failure> {
        let sessions = self.sessions()?;
        match named {
            Some(named) => Ok(find(&sessions, named)?),
            None => only_detached(&sessions),
        }
    }

    fn programs(&mut self, session: SessionId) -> Result<Vec<String>, SessionError> {
        self.needs_commands()?;
        match self.ask(Question::ProgramNames { session })? {
            Answer::ProgramNames { programs } => Ok(programs),
            other => Err(SessionError::UnexpectedAnswer(Box::new(other))),
        }
    }

    fn protected_tabs(&mut self) -> Result<BTreeSet<(SessionId, TerminalId)>, SessionError> {
        if self.version < PROTECT_TABS {
            return Ok(BTreeSet::new());
        }
        match self.ask(Question::ProtectedTabs)? {
            Answer::ProtectedTabs { tabs } => Ok(tabs.into_iter().collect()),
            other => Err(SessionError::UnexpectedAnswer(Box::new(other))),
        }
    }

    /// Asks the window `terminal` was last typed in from to show `session` too.
    fn show_in_window(
        &mut self,
        terminal: TerminalId,
        session: SessionId,
    ) -> Result<(), SessionError> {
        if self.version < 2 {
            return Err(SessionError::ShowNeedsNewerServer);
        }
        self.send(&Request::ShowSession { terminal, session })
    }

    fn start(
        &mut self,
        name: Option<String>,
        directory: Option<PathBuf>,
        command: Vec<OsString>,
    ) -> Result<SessionId, Failure> {
        let Answer::Session { session } = self.ask(Question::NewSession)? else {
            return Err(SessionError::NoSessionCreated.into());
        };
        if name.is_some() {
            self.send(&Request::NameSession { session, name })?;
        }
        let answer = self.ask(Question::OpenTab {
            session,
            index: 0,
            command: first_command(directory, command),
            size: DETACHED_SIZE,
        })?;
        match answer {
            Answer::Opened { .. } => Ok(session),
            other => Err(SessionError::UnexpectedAnswer(Box::new(other)).into()),
        }
    }
}

/// What the first tab of a new session runs, as a window would start it from here.
fn first_command(directory: Option<PathBuf>, command: Vec<OsString>) -> Command {
    let here = std::env::current_dir().unwrap_or_default();
    let directory = directory.map_or_else(|| here.clone(), |directory| here.join(directory));
    let named = !command.is_empty();
    let argv = if named {
        command.into_iter().map(lossy).collect()
    } else {
        Config::load(None).argv()
    };
    Command {
        hold: named,
        argv,
        directory: Some(Bytes(directory.into_os_string().into_vec())),
        env: std::env::vars().collect(),
    }
}

fn only_detached(sessions: &[SessionEntry]) -> Result<SessionId, Failure> {
    let mut detached = sessions
        .iter()
        .filter(|session| session.clients == 0 && !session.tabs.is_empty());
    match (detached.next(), detached.next()) {
        (Some(session), None) => Ok(session.session),
        (None, _) => Err(SessionError::NoneDetached.into()),
        (Some(_), Some(_)) => Err(UsageError::MultipleDetached.into()),
    }
}

/// A line for each session: its number, name, tabs and panes, whether a window shows it,
/// and its first tab's title.
fn listing(sessions: &[SessionEntry], protected: &BTreeSet<(SessionId, TerminalId)>) -> String {
    let mut listing = String::new();
    for entry in sessions {
        let count =
            |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        let title = entry.tabs.first().map_or("", |tab| {
            tab.name
                .as_deref()
                .filter(|name| !name.is_empty())
                .unwrap_or(&tab.title)
        });
        let is_protected = entry
            .tabs
            .iter()
            .any(|tab| protected.contains(&(entry.session, tab.terminal)));
        let state = match (entry.clients > 0, is_protected) {
            (true, true) => "shown, protected",
            (true, false) => "shown",
            (false, true) => "detached, protected",
            (false, false) => "detached",
        };
        let _ = writeln!(
            listing,
            "{:>4}  {:<12}  {}, {}  {}  {}",
            entry.session.0,
            entry.name.as_deref().unwrap_or("-"),
            count(entry.tabs.len(), "tab", "tabs"),
            count(entry.panes as usize, "pane", "panes"),
            state,
            title,
        );
    }
    listing
}

/// The session `target` names, by its number or its name.
fn find(sessions: &[SessionEntry], target: &str) -> Result<SessionId, SessionError> {
    sessions
        .iter()
        .find(|entry| entry.session.0.to_string() == target)
        .or_else(|| {
            sessions
                .iter()
                .find(|entry| entry.name.as_deref() == Some(target))
        })
        .map(|entry| entry.session)
        .ok_or_else(|| SessionError::NotFound(target.to_owned()))
}

/// The terminal this program runs in, when that is one of Caret's.
fn own_terminal() -> Option<TerminalId> {
    std::env::var("CARET_TERMINAL")
        .ok()?
        .parse()
        .ok()
        .map(TerminalId)
}

#[cfg(test)]
mod tests;
