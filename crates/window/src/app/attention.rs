//! What programs do to be noticed: ringing the bell, and finishing a command or asking
//! for a notification while their tab is out of sight, which marks the tab and, for a
//! long command or a notification, notifies the desktop.

use std::time::Duration;

use caret_protocol::TerminalId;
use gettextrs::gettext;

use super::App;
use crate::notifications::{Clicked, Notice, Notifier};

/// A command that ran this long notifies the desktop when it finishes out of sight.
const NOTIFY_AFTER: Duration = Duration::from_secs(10);

impl App {
    pub(super) fn bell(&mut self, terminal: TerminalId) {
        if self.tab_of(terminal).is_none() {
            return;
        }
        if self.config.audible_bell {
            self.ui.bell();
        }
        self.draw_attention(terminal);
    }

    /// A notification a program asked for, titled with its tab's title if it has none.
    pub(super) fn program_notification(
        &mut self,
        terminal: TerminalId,
        title: String,
        body: String,
    ) {
        if !self.config.program_notifications || !self.draw_attention(terminal) {
            return;
        }
        let title = if title.is_empty() {
            self.tab_title(terminal)
        } else {
            title
        };
        self.notify(Notice {
            terminal,
            title,
            body,
        });
    }

    pub(super) fn command_finished(
        &mut self,
        terminal: TerminalId,
        seconds: u64,
        status: Option<i32>,
    ) {
        if !self.draw_attention(terminal) || Duration::from_secs(seconds) < NOTIFY_AFTER {
            return;
        }
        let title = match status {
            Some(0) | None => gettext("Command Finished"),
            Some(_) => gettext("Command Failed"),
        };
        self.notify(Notice {
            terminal,
            title,
            body: self.tab_title(terminal),
        });
    }

    fn notify(&mut self, notice: Notice) {
        if self.notifier.is_none() {
            match crate::told::channel() {
                Ok((sender, clicks)) => {
                    let me = self.me.clone();
                    self.follow(clicks, move |clicked| {
                        super::view::with(&me, |app| app.notification_clicked(clicked));
                    });
                    self.notifier = Some(Notifier::start(sender));
                }
                Err(error) => tracing::warn!("following notification clicks: {error}"),
            }
        }
        if let Some(notifier) = &self.notifier {
            notifier.notify(notice);
        }
    }

    /// Shows the tab a clicked notification was for and brings the window up.
    fn notification_clicked(&mut self, clicked: Clicked) {
        let Some(index) = self.tab_of(clicked.terminal) else {
            return;
        };
        self.show(index);
        if let Some(token) = clicked.token {
            self.ui.activate(token);
        }
    }
}
