//! A tab's panes: a tree of splits whose leaves are terminals, as the server keeps it
//! and its clients draw it.

use crate::messages::{Command, Size, TerminalId};
use crate::wire::variants;

/// What a `share` is out of.
pub const WHOLE: u16 = 10_000;

/// The panes a tab may have, few enough that its tree, however lopsided, nests no deeper
/// than a message may.
pub const MOST_PANES: usize = crate::wire::DEEPEST;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Pane {
        terminal: TerminalId,
    },
    Split {
        /// The divider is upright, so the two sides are next to each other.
        vertical: bool,
        /// The first side's part of the room, out of [`WHOLE`].
        share: u16,
        first: Box<Node>,
        second: Box<Node>,
    },
}
variants!(Node {
    0 => Pane { terminal },
    1 => Split { vertical, share, first, second },
});

/// What a tab's one pane is to become.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// The pane the tab has, its program running on.
    Kept,
    Run {
        command: Command,
        size: Size,
    },
    Split {
        /// As in [`Node::Split`].
        vertical: bool,
        share: u16,
        first: Box<Plan>,
        second: Box<Plan>,
    },
}
variants!(Plan {
    0 => Kept,
    1 => Run { command, size },
    2 => Split { vertical, share, first, second },
});

impl Plan {
    /// How many panes it makes.
    #[must_use]
    pub fn panes(&self) -> usize {
        match self {
            Self::Kept | Self::Run { .. } => 1,
            Self::Split { first, second, .. } => first.panes() + second.panes(),
        }
    }

    /// How many times it keeps the pane there is, which only once makes sense.
    #[must_use]
    pub fn kept(&self) -> usize {
        match self {
            Self::Kept => 1,
            Self::Run { .. } => 0,
            Self::Split { first, second, .. } => first.kept() + second.kept(),
        }
    }
}

/// Which side of a pane another goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Above,
    Below,
}
variants!(Side {
    0 => Left,
    1 => Right,
    2 => Above,
    3 => Below,
});

impl Node {
    /// Every pane's terminal, left to right and top to bottom.
    #[must_use]
    pub fn panes(&self) -> Vec<TerminalId> {
        let mut panes = Vec::new();
        self.collect(&mut panes);
        panes
    }

    fn collect(&self, panes: &mut Vec<TerminalId>) {
        match self {
            Self::Pane { terminal } => panes.push(*terminal),
            Self::Split { first, second, .. } => {
                first.collect(panes);
                second.collect(panes);
            }
        }
    }

    #[must_use]
    pub fn first(&self) -> TerminalId {
        match self {
            Self::Pane { terminal } => *terminal,
            Self::Split { first, .. } => first.first(),
        }
    }

    #[must_use]
    pub fn contains(&self, terminal: TerminalId) -> bool {
        match self {
            Self::Pane { terminal: pane } => *pane == terminal,
            Self::Split { first, second, .. } => {
                first.contains(terminal) || second.contains(terminal)
            }
        }
    }

    /// Splits `at`'s pane in two halves, `added` after it; false when there is no such
    /// pane.
    pub fn split(&mut self, at: TerminalId, added: TerminalId, vertical: bool) -> bool {
        match self {
            Self::Pane { terminal } if *terminal == at => {
                *self = Self::Split {
                    vertical,
                    share: WHOLE / 2,
                    first: Box::new(Self::Pane { terminal: at }),
                    second: Box::new(Self::Pane { terminal: added }),
                };
                true
            }
            Self::Pane { .. } => false,
            Self::Split { first, second, .. } => {
                first.split(at, added, vertical) || second.split(at, added, vertical)
            }
        }
    }

    /// Puts `added` in half of `at`'s room, on its `side`; false when there is no such
    /// pane.
    pub fn beside(&mut self, at: TerminalId, added: TerminalId, side: Side) -> bool {
        let vertical = matches!(side, Side::Left | Side::Right);
        if !self.split(at, added, vertical) {
            return false;
        }
        if matches!(side, Side::Left | Side::Above) {
            self.swap(at, added);
        }
        true
    }

    /// Trades the places of two panes; false unless both are in the tree.
    pub fn swap(&mut self, one: TerminalId, other: TerminalId) -> bool {
        if !self.contains(one) || !self.contains(other) {
            return false;
        }
        self.trade(one, other);
        true
    }

    fn trade(&mut self, one: TerminalId, other: TerminalId) {
        match self {
            Self::Pane { terminal } if *terminal == one => *terminal = other,
            Self::Pane { terminal } if *terminal == other => *terminal = one,
            Self::Pane { .. } => {}
            Self::Split { first, second, .. } => {
                first.trade(one, other);
                second.trade(one, other);
            }
        }
    }

    /// The tree without `terminal`'s pane, its neighbour taking the room; none when it
    /// was the last.
    #[must_use]
    pub fn without(self, terminal: TerminalId) -> Option<Self> {
        match self {
            Self::Pane { terminal: pane } if pane == terminal => None,
            Self::Pane { .. } => Some(self),
            Self::Split {
                vertical,
                share,
                first,
                second,
            } => match (first.without(terminal), second.without(terminal)) {
                (Some(first), Some(second)) => Some(Self::Split {
                    vertical,
                    share,
                    first: Box::new(first),
                    second: Box::new(second),
                }),
                (Some(only), None) | (None, Some(only)) => Some(only),
                (None, None) => None,
            },
        }
    }

    /// The share of the side before the divider just before `terminal`'s pane.
    #[must_use]
    pub fn share(&self, terminal: TerminalId) -> Option<u16> {
        match self {
            Self::Pane { .. } => None,
            Self::Split {
                share,
                first,
                second,
                ..
            } => {
                if second.first() == terminal {
                    return Some(*share);
                }
                first.share(terminal).or_else(|| second.share(terminal))
            }
        }
    }

    /// Moves the divider just before `terminal`'s pane, giving the side before it
    /// `share`; false when no divider comes just before it.
    pub fn divide(&mut self, terminal: TerminalId, share: u16) -> bool {
        match self {
            Self::Pane { .. } => false,
            Self::Split {
                share: own,
                first,
                second,
                ..
            } => {
                if second.first() == terminal {
                    *own = share.clamp(1, WHOLE - 1);
                    return true;
                }
                first.divide(terminal, share) || second.divide(terminal, share)
            }
        }
    }
}

#[cfg(test)]
mod tests;
