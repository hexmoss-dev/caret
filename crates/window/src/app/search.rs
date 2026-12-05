//! Finding text in the history: the find bar's field, and the questions it asks the
//! server.

use caret_protocol::{Question, Select};

use super::view::Search;
use super::{App, Asked};

impl App {
    /// Opens the find bar, or gives its field the keys if it is open.
    pub(super) fn open_search(&mut self) {
        if self.chrome.sessions.is_some() {
            self.open_session_search();
            return;
        }
        if self.chrome.search.is_none() {
            self.chrome.search = Some(Search {
                found: true,
                ..Search::default()
            });
            self.changed();
        }
        self.ui.focus("find");
    }

    pub(super) fn close_search(&mut self) {
        if self.chrome.search.take().is_some() {
            self.select(Select::Clear);
            self.changed();
            self.ui.focus("terminal");
        }
    }

    /// Takes the field's text as it is typed: a new text is found from the bottom up
    /// again.
    pub(super) fn search_typed(&mut self, text: String) {
        let Some(search) = &mut self.chrome.search else {
            return;
        };
        if search.text == text {
            return;
        }
        search.text = text;
        self.select(Select::Clear);
        self.find(true);
    }

    /// Finds the field's text upwards or downwards from the selection.
    pub(super) fn find(&mut self, upwards: bool) {
        let terminal = self.terminal();
        let (Some(search), Some(terminal)) = (&mut self.chrome.search, terminal) else {
            return;
        };
        self.searches += 1;
        if search.text.is_empty() {
            if !search.found {
                search.found = true;
                self.changed();
            }
            return;
        }
        let id = self.server.ask(Question::Find {
            terminal,
            text: search.text.clone(),
            upwards,
        });
        self.asked.insert(id, Asked::Find(self.searches));
    }

    /// Shows whether the text was found, unless another search has started since.
    pub(super) fn found(&mut self, search: u32, found: bool) {
        if let Some(bar) = &mut self.chrome.search
            && search == self.searches
            && bar.found != found
        {
            bar.found = found;
            self.changed();
        }
    }
}
