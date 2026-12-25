//! The command line: where the first tab starts and what it runs, or which sessions the
//! window shows instead of a new one; or what else `caret` does from a shell. `-e` and `-x`
//! run the rest of it as a command, as other terminals and `xdg-terminal-exec` expect.

mod completions;
mod json;
mod session;

use std::ffi::OsString;
use std::path::PathBuf;

use caret_protocol::{Answer, Message, Question, Request, SessionId};
use clap::{Args, Parser, Subcommand};
use clap_complete::ArgValueCandidates;

pub use completions::{VAR as COMPLETE, run as completions};
pub use session::run as session;

#[derive(Debug, Parser)]
#[command(
    name = "caret",
    version,
    about = "Terminal for Wayland.",
    args_conflicts_with_subcommands = true
)]
pub struct Cli {
    #[command(subcommand)]
    noun: Option<Noun>,
    #[command(flatten)]
    start: StartArguments,
}

#[derive(Debug, Subcommand)]
pub enum Noun {
    /// Lists the sessions, or acts on one.
    Session(session::SessionCommand),
    /// Prints or installs a shell's completions.
    Completions(completions::CompletionsCommand),
}

#[derive(Debug, Args)]
struct StartArguments {
    /// Start in DIRECTORY.
    #[arg(
        short = 'w',
        long = "working-directory",
        value_name = "DIRECTORY",
        value_hint = clap::ValueHint::DirPath
    )]
    directory: Option<PathBuf>,
    /// Open with the settings of profile NAME.
    #[arg(long, value_name = "NAME", add = ArgValueCandidates::new(completions::profiles))]
    profile: Option<String>,
    /// Lay out the first tab as split preset NAME.
    #[arg(
        long,
        value_name = "NAME",
        conflicts_with_all = ["attach", "session"],
        add = ArgValueCandidates::new(completions::presets)
    )]
    preset: Option<String>,
    /// Show the windows that were detached.
    #[arg(long)]
    attach: bool,
    /// This session, which another window started with `--attach` handed on.
    #[arg(long, value_name = "NUMBER", hide = true)]
    session: Option<u32>,
    /// Run the rest of the line as a command.
    #[arg(short = 'e', visible_short_alias = 'x')]
    execute: bool,
    /// The program the first tab runs, and its arguments; the shell when left out.
    #[arg(value_name = "COMMAND", trailing_var_arg = true)]
    command: Vec<OsString>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Start {
    pub directory: Option<PathBuf>,
    /// The program the first tab runs, and its arguments; the shell when empty.
    pub command: Vec<String>,
    pub attach: Attach,
    /// The profile whose settings the window takes over the others.
    pub profile: Option<String>,
    /// The split preset the first tab takes.
    pub preset: Option<String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub enum Attach {
    /// A new session.
    #[default]
    No,
    /// Every session no window shows, each in a window of its own.
    Detached,
    /// This session, which another window started with `--attach` handed on.
    Session(SessionId),
}

impl Cli {
    /// What the line asks for: one of the nouns, or else a window.
    pub fn parsed(self) -> Result<Noun, Start> {
        let start = self.start;
        self.noun.ok_or_else(|| Start {
            directory: start.directory,
            command: start.command.into_iter().map(lossy).collect(),
            attach: match (start.session, start.attach) {
                (Some(session), _) => Attach::Session(SessionId(session)),
                (None, true) => Attach::Detached,
                (None, false) => Attach::No,
            },
            profile: start.profile,
            preset: start.preset,
        })
    }
}

/// `argument` as text, with what is not UTF-8 in it replaced.
fn lossy(argument: OsString) -> String {
    argument
        .into_string()
        .unwrap_or_else(|argument| argument.to_string_lossy().into_owned())
}

#[derive(Debug, thiserror::Error)]
pub enum DetachedError {
    #[error(transparent)]
    Connect(#[from] caret_protocol::client::ConnectError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("the server closed the connection")]
    Closed,
}

/// The sessions no window shows that still have tabs, asked of the server.
///
/// # Errors
///
/// When the server cannot be reached, or answers something else.
pub fn detached() -> Result<Vec<SessionId>, DetachedError> {
    let (mut stream, _) = caret_protocol::client::connect(crate::APP_ID, caret_protocol::NEWEST)?;
    let question = Request::Ask {
        id: 1,
        question: Question::Sessions,
    };
    caret_protocol::send(&mut stream, &question)?;
    loop {
        match caret_protocol::receive::<Message>(&mut stream)? {
            Some(Message::Answer {
                id: 1,
                answer: Answer::Sessions { sessions },
            }) => {
                return Ok(sessions
                    .into_iter()
                    .filter(|session| session.clients == 0 && !session.tabs.is_empty())
                    .map(|session| session.session)
                    .collect());
            }
            Some(_) => {}
            None => return Err(DetachedError::Closed),
        }
    }
}

#[cfg(test)]
mod tests;
