//! Split presets: layouts named in `config.toml`, each pane with what it runs and where.
//! Nothing here needs a window, which starts them from what `Preset` gives it.

use std::collections::{HashMap, VecDeque};

use caret_protocol::TerminalId;
use caret_protocol::layout::{MOST_PANES, Node, WHOLE};
use toml_edit::{Item, TableLike};

use crate::shortcuts::Shortcut;

/// How deep a layout's parentheses may go, which reading them recurses into: a line of the
/// settings must not be able to run the window out of stack.
const DEEPEST_PARENTHESES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PresetError {
    #[error("`layout` is not text")]
    LayoutNotText,
    #[error("`shortcut` is not a key such as \"Ctrl+Alt+1\"")]
    InvalidShortcut,
    #[error("`panes` is not a table")]
    PanesNotTable,
    #[error("it has no setting `{0}`")]
    UnknownSetting(String),
    #[error("it has no `layout`")]
    MissingLayout,
    #[error("its `layout` has only one pane")]
    SinglePane,
    #[error("its `layout` has no pane `{0}`")]
    UnknownPane(String),
    #[error("more than one pane has `keep`")]
    MultipleKeep,
    #[error("pane `{0}` has both `keep` and `command`, and a kept pane is already running")]
    KeepWithCommand(String),
    #[error("pane `{0}` is not a table")]
    PaneNotTable(String),
    #[error("pane `{0}`: `command` is not text")]
    CommandNotText(String),
    #[error("pane `{0}`: `command` has an open quote")]
    CommandOpenQuote(String),
    #[error("pane `{0}`: `directory` is not text")]
    DirectoryNotText(String),
    #[error("pane `{0}`: `keep` is not true or false")]
    KeepNotBool(String),
    #[error("pane `{pane}` has no setting `{key}`")]
    UnknownPaneSetting { pane: String, key: String },
    #[error("`{0}` is not from 1% to 99%")]
    InvalidPercent(String),
    #[error("`layout` has a `)` without its `(`")]
    UnmatchedClose,
    #[error("`layout` has more than {} panes", MOST_PANES)]
    TooManyPanes,
    #[error("`layout` needs parentheses between `|` and `/`")]
    MixedDirections,
    #[error("`layout` gives a size to what has all the room")]
    SizedSinglePart,
    #[error("`layout` nests its parentheses too deep")]
    TooDeep,
    #[error("`layout` has a `(` without its `)`")]
    UnmatchedOpen,
    #[error("`layout` is missing a pane")]
    MissingPane,
    #[error("`layout` asks for {0}% of the room in one row")]
    InvalidRowTotal(u32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Preset {
    pub name: String,
    pub shape: Shape,
    pub shortcut: Option<Shortcut>,
    /// Every pane has a command, which leaves no pane for a running program: the layout
    /// always opens in a new tab.
    pub opens_tab: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Pane(PresetPane),
    Split {
        vertical: bool,
        share: u16,
        first: Box<Shape>,
        second: Box<Shape>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PresetPane {
    pub name: String,
    /// The program and its arguments; the shell when empty.
    pub command: Vec<String>,
    pub directory: Option<String>,
    /// The running program goes here.
    pub keep: bool,
}

impl Preset {
    /// The preset `name` as `table`, its file, gives it, or what is wrong with it.
    pub fn read(name: &str, table: &dyn TableLike) -> Result<Self, PresetError> {
        let mut layout = None;
        let mut shortcut = None;
        let mut settings = HashMap::new();
        for (key, item) in table.iter() {
            match key {
                "layout" => layout = Some(item.as_str().ok_or(PresetError::LayoutNotText)?),
                "shortcut" => {
                    shortcut = Some(
                        item.as_str()
                            .and_then(Shortcut::parse)
                            .ok_or(PresetError::InvalidShortcut)?,
                    );
                }
                "panes" => {
                    let panes = item.as_table_like().ok_or(PresetError::PanesNotTable)?;
                    for (pane, item) in panes.iter() {
                        settings.insert(pane.to_owned(), pane_settings(pane, item)?);
                    }
                }
                _ => return Err(PresetError::UnknownSetting(key.to_owned())),
            }
        }
        let mut shape = parse_layout(layout.ok_or(PresetError::MissingLayout)?)?;
        let opens_tab = shape.settle(&settings)?;
        Ok(Self {
            name: name.to_owned(),
            shape,
            shortcut,
            opens_tab,
        })
    }

    /// The pane the running program goes to, or the one a new tab of the layout starts with.
    pub fn kept(&self) -> &PresetPane {
        self.shape
            .panes()
            .into_iter()
            .find(|pane| pane.keep)
            .expect("`settle` marks a pane to keep")
    }

    /// Each pane's rectangle in a square of side 1, as `[x, y, width, height]`.
    pub fn picture(&self) -> Vec<[f32; 4]> {
        let mut rects = Vec::new();
        self.shape.rects([0.0, 0.0, 1.0, 1.0], &mut rects);
        rects
    }
}

impl Shape {
    pub fn panes(&self) -> Vec<&PresetPane> {
        match self {
            Self::Pane(pane) => vec![pane],
            Self::Split { first, second, .. } => {
                let mut panes = first.panes();
                panes.extend(second.panes());
                panes
            }
        }
    }

    fn panes_mut(&mut self) -> Vec<&mut PresetPane> {
        match self {
            Self::Pane(pane) => vec![pane],
            Self::Split { first, second, .. } => {
                let mut panes = first.panes_mut();
                panes.extend(second.panes_mut());
                panes
            }
        }
    }

    fn rects(&self, [x, y, width, height]: [f32; 4], rects: &mut Vec<[f32; 4]>) {
        match self {
            Self::Pane(_) => rects.push([x, y, width, height]),
            Self::Split {
                vertical,
                share,
                first,
                second,
            } => {
                let part = f32::from(*share) / f32::from(WHOLE);
                if *vertical {
                    first.rects([x, y, width * part, height], rects);
                    second.rects([x + width * part, y, width * (1.0 - part), height], rects);
                } else {
                    first.rects([x, y, width, height * part], rects);
                    second.rects([x, y + height * part, width, height * (1.0 - part)], rects);
                }
            }
        }
    }

    /// Gives each pane its settings, and marks the one to keep where none is: the first
    /// that starts nothing of its own.
    /// Gives the panes their settings and marks the one to keep, and says whether the
    /// layout has to open in a new tab. A name used twice gives both panes its settings.
    fn settle(&mut self, settings: &HashMap<String, PresetPane>) -> Result<bool, PresetError> {
        let mut panes = self.panes_mut();
        if panes.len() < 2 {
            return Err(PresetError::SinglePane);
        }
        if let Some(unknown) = settings
            .keys()
            .find(|name| !panes.iter().any(|pane| pane.name == **name))
        {
            return Err(PresetError::UnknownPane(unknown.clone()));
        }
        for pane in &mut panes {
            if let Some(set) = settings.get(&pane.name) {
                **pane = PresetPane {
                    name: std::mem::take(&mut pane.name),
                    ..set.clone()
                };
            }
        }
        if panes.iter().filter(|pane| pane.keep).count() > 1 {
            return Err(PresetError::MultipleKeep);
        }
        if let Some(pane) = panes
            .iter()
            .find(|pane| pane.keep && !pane.command.is_empty())
        {
            return Err(PresetError::KeepWithCommand(pane.name.clone()));
        }
        if panes.iter().any(|pane| pane.keep) {
            return Ok(false);
        }
        let opens_tab = panes.iter().all(|pane| !pane.command.is_empty());
        if let Some(pane) = panes
            .iter_mut()
            .find(|pane| opens_tab || pane.command.is_empty())
        {
            pane.keep = true;
        }
        Ok(opens_tab)
    }

    /// The tree with made-up terminals in order, to find where the panes go.
    pub fn tree(&self) -> Node {
        let mut next = u32::MAX;
        self.tree_from(&mut next)
    }

    fn tree_from(&self, next: &mut u32) -> Node {
        match self {
            Self::Pane(_) => {
                let terminal = TerminalId(*next);
                *next -= 1;
                Node::Pane { terminal }
            }
            Self::Split {
                vertical,
                share,
                first,
                second,
            } => Node::Split {
                vertical: *vertical,
                share: *share,
                first: Box::new(first.tree_from(next)),
                second: Box::new(second.tree_from(next)),
            },
        }
    }
}

fn pane_settings(name: &str, item: &Item) -> Result<PresetPane, PresetError> {
    let table = item
        .as_table_like()
        .ok_or_else(|| PresetError::PaneNotTable(name.to_owned()))?;
    let mut pane = PresetPane::default();
    for (key, value) in table.iter() {
        match key {
            "command" => {
                let line = value
                    .as_str()
                    .ok_or_else(|| PresetError::CommandNotText(name.to_owned()))?;
                pane.command = shlex::split(line)
                    .ok_or_else(|| PresetError::CommandOpenQuote(name.to_owned()))?;
            }
            "directory" => {
                let directory = value
                    .as_str()
                    .ok_or_else(|| PresetError::DirectoryNotText(name.to_owned()))?;
                pane.directory = Some(directory.to_owned());
            }
            "keep" => {
                pane.keep = value
                    .as_bool()
                    .ok_or_else(|| PresetError::KeepNotBool(name.to_owned()))?;
            }
            _ => {
                return Err(PresetError::UnknownPaneSetting {
                    pane: name.to_owned(),
                    key: key.to_owned(),
                });
            }
        }
    }
    Ok(pane)
}

#[derive(Debug, PartialEq)]
enum Token<'a> {
    Name(&'a str),
    Percent(u8),
    Side,
    Under,
    Open,
    Close,
}

fn tokens(layout: &str) -> Result<Vec<Token<'_>>, PresetError> {
    let mut tokens = Vec::new();
    let mut rest = layout.trim_start();
    while let Some(first) = rest.chars().next() {
        let length = match first {
            '|' | '/' | '(' | ')' => {
                tokens.push(match first {
                    '|' => Token::Side,
                    '/' => Token::Under,
                    '(' => Token::Open,
                    _ => Token::Close,
                });
                1
            }
            _ => {
                let word = rest
                    .split(|c: char| c.is_whitespace() || "|/()".contains(c))
                    .next()
                    .unwrap_or(rest);
                tokens.push(match word.strip_suffix('%') {
                    Some(number) => Token::Percent(
                        number
                            .parse()
                            .ok()
                            .filter(|percent| (1..100).contains(percent))
                            .ok_or_else(|| PresetError::InvalidPercent(word.to_owned()))?,
                    ),
                    None => Token::Name(word),
                });
                word.len()
            }
        };
        rest = rest[length..].trim_start();
    }
    Ok(tokens)
}

/// `layout` as a tree of panes without their settings, each named once.
fn parse_layout(layout: &str) -> Result<Shape, PresetError> {
    let tokens = tokens(layout)?;
    let mut parser = Parser {
        tokens: &tokens,
        at: 0,
        panes: 0,
        depth: 0,
    };
    let shape = parser.group()?;
    if parser.at < parser.tokens.len() {
        return Err(PresetError::UnmatchedClose);
    }
    if parser.panes > MOST_PANES {
        return Err(PresetError::TooManyPanes);
    }
    Ok(shape)
}

struct Parser<'a> {
    tokens: &'a [Token<'a>],
    at: usize,
    panes: usize,
    /// How many parentheses are open, which the parser recurses into.
    depth: usize,
}

impl<'a> Parser<'a> {
    fn next(&mut self) -> Option<&'a Token<'a>> {
        let token = self.tokens.get(self.at);
        self.at += 1;
        token
    }

    /// Panes and groups all side by side or all under each other.
    fn group(&mut self) -> Result<Shape, PresetError> {
        let first = self.part()?;
        let Some(token @ (Token::Side | Token::Under)) = self.tokens.get(self.at) else {
            let (shape, percent) = first;
            if percent.is_some() {
                return Err(PresetError::SizedSinglePart);
            }
            return Ok(shape);
        };
        let vertical = *token == Token::Side;
        let mut parts = vec![first];
        while let Some(token @ (Token::Side | Token::Under)) = self.tokens.get(self.at) {
            self.at += 1;
            let side = *token == Token::Side;
            if side != vertical {
                return Err(PresetError::MixedDirections);
            }
            parts.push(self.part()?);
        }
        joined(parts, vertical)
    }

    /// A pane or a group in parentheses, and the size it asks for.
    fn part(&mut self) -> Result<(Shape, Option<u8>), PresetError> {
        let shape = match self.next() {
            Some(Token::Name(name)) => {
                self.panes += 1;
                Shape::Pane(PresetPane {
                    name: (*name).to_owned(),
                    ..PresetPane::default()
                })
            }
            Some(Token::Open) => {
                if self.depth == DEEPEST_PARENTHESES {
                    return Err(PresetError::TooDeep);
                }
                self.depth += 1;
                let shape = self.group()?;
                self.depth -= 1;
                if self.next() != Some(&Token::Close) {
                    return Err(PresetError::UnmatchedOpen);
                }
                shape
            }
            _ => return Err(PresetError::MissingPane),
        };
        let percent = if let Some(&Token::Percent(percent)) = self.tokens.get(self.at) {
            self.at += 1;
            Some(percent)
        } else {
            None
        };
        Ok((shape, percent))
    }
}

/// `parts` in a row, those without a size sharing what the others leave.
fn joined(parts: Vec<(Shape, Option<u8>)>, vertical: bool) -> Result<Shape, PresetError> {
    let asked: u32 = parts
        .iter()
        .filter_map(|(_, percent)| percent.map(u32::from))
        .sum();
    let unsized_parts = parts
        .iter()
        .filter(|(_, percent)| percent.is_none())
        .count() as u32;
    if asked > 100 || (unsized_parts > 0 && asked >= 100) || (unsized_parts == 0 && asked != 100) {
        return Err(PresetError::InvalidRowTotal(asked));
    }
    let rest = if unsized_parts == 0 {
        0.0
    } else {
        f64::from(100 - asked) / f64::from(unsized_parts)
    };
    let mut sized: VecDeque<(Shape, f64)> = parts
        .into_iter()
        .map(|(shape, percent)| (shape, percent.map_or(rest, f64::from)))
        .collect();
    let Some(first) = sized.pop_front() else {
        return Err(PresetError::MissingPane);
    };
    Ok(fold_row(first, sized, vertical))
}

/// Binary splits for a row of `parts`, each split's first side the row's next part.
fn fold_row(
    (first, room): (Shape, f64),
    mut rest: VecDeque<(Shape, f64)>,
    vertical: bool,
) -> Shape {
    let Some(next) = rest.pop_front() else {
        return first;
    };
    let others: f64 = next.1 + rest.iter().map(|(_, size)| size).sum::<f64>();
    let share = (room / (room + others) * f64::from(WHOLE)).round() as u16;
    Shape::Split {
        vertical,
        share: share.clamp(1, WHOLE - 1),
        first: Box::new(first),
        second: Box::new(fold_row(next, rest, vertical)),
    }
}

/// A pane of a layout being saved.
#[derive(Debug, PartialEq, Eq)]
pub struct SavedPane {
    pub name: String,
    pub command: Option<String>,
    pub directory: Option<String>,
    pub keep: bool,
}

/// The `layout` line and the panes of `root`, as a preset saves them: each pane runs the
/// program `programs` has for it, and `focused` is kept if it has none. Panes have numbers
/// for names, as their programs do not tell them apart.
pub fn saved(
    root: &Node,
    focused: TerminalId,
    programs: &HashMap<TerminalId, String>,
    directories: &HashMap<TerminalId, String>,
) -> (String, Vec<SavedPane>) {
    let names: HashMap<TerminalId, String> = root
        .panes()
        .into_iter()
        .enumerate()
        .map(|(at, terminal)| (terminal, format!("pane{}", at + 1)))
        .collect();
    let panes = root
        .panes()
        .into_iter()
        .map(|terminal| SavedPane {
            name: names[&terminal].clone(),
            command: programs.get(&terminal).cloned(),
            directory: directories.get(&terminal).cloned(),
            keep: terminal == focused && !programs.contains_key(&terminal),
        })
        .collect();
    (layout_line(root, &names), panes)
}

fn layout_line(node: &Node, names: &HashMap<TerminalId, String>) -> String {
    match node {
        Node::Pane { terminal } => names[terminal].clone(),
        Node::Split {
            vertical,
            share,
            first,
            second,
        } => {
            let side = |side: &Node| match side {
                Node::Pane { .. } => layout_line(side, names),
                Node::Split { .. } => format!("({})", layout_line(side, names)),
            };
            let percent = (u32::from(*share) * 100 + u32::from(WHOLE) / 2) / u32::from(WHOLE);
            let percent = percent.clamp(1, 99);
            format!(
                "{} {percent}% {} {} {}%",
                side(first),
                if *vertical { '|' } else { '/' },
                side(second),
                100 - percent,
            )
        }
    }
}

#[cfg(test)]
mod tests;
