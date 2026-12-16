//! Directives: the constructs beyond Markdown. A block directive opens with
//! `::: kind argument` and closes with a line opening with `:::`; a one-line
//! instruction is `:: kind argument`. Settings may stand on the opening line
//! or be attached to the closing one. The cases are in
//! `tests/conformance/directive-cases.json`.

use crate::document::format::settings::{Settings, parse_group};

/// Which fence opens a directive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fence {
    /// `:::`, a block with a body.
    Block,
    /// `::`, a one-line instruction.
    Line,
}

impl Fence {
    /// The fence as written.
    #[must_use]
    pub fn text(self) -> &'static str {
        match self {
            Self::Block => ":::",
            Self::Line => "::",
        }
    }
}

/// A directive's opening line, read.
#[derive(Clone, Debug, PartialEq)]
pub struct Header {
    /// Its fence.
    pub fence: Fence,
    /// Its kind word: `figure`, `example`, `columns`.
    pub kind: String,
    /// The rest of the line before any settings: a file name, a title.
    pub argument: String,
    /// The settings on the opening line.
    pub settings: Settings,
}

/// The fence and kind opening `line`, with the byte where the kind ends, if
/// the line opens a directive: `:::` or `::`, then spaces, then a lowercase
/// word.
#[must_use]
pub fn opening(line: &str) -> Option<(Fence, &str, usize)> {
    let (fence, rest) = if let Some(rest) = line.strip_prefix(":::") {
        (Fence::Block, rest)
    } else {
        (Fence::Line, line.strip_prefix("::")?)
    };
    let word = rest.trim_start_matches([' ', '\t']);
    let has_space = word.len() < rest.len();
    let kind_length = word
        .find(|character: char| {
            !(character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-')
        })
        .unwrap_or(word.len());
    let kind = &word[..kind_length];
    let opens = has_space && kind.starts_with(|character: char| character.is_ascii_lowercase());
    let kind_end = line.len() - word.len() + kind_length;

    opens.then_some((fence, kind, kind_end))
}

/// Whether `line` closes a block directive: `:::` then nothing, or settings.
#[must_use]
pub fn is_closing(line: &str) -> bool {
    line.strip_prefix(":::")
        .map(|rest| rest.trim_start_matches([' ', '\t']))
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('{'))
}

/// Reads a directive's opening line, or none if it does not open one.
#[must_use]
pub fn parse_header(line: &str) -> Option<Header> {
    let header = opening(line).and_then(|(fence, kind, kind_end)| {
        let rest = &line[kind_end..];
        let separated = rest.is_empty() || rest.starts_with([' ', '\t']);
        let rest = rest.trim();
        let (argument, settings) = match rest.find('{').filter(|_| rest.ends_with('}')) {
            Some(open) => (rest[..open].trim(), parse_group(&rest[open..])),
            None => (rest, Settings::default()),
        };

        separated.then(|| Header {
            fence,
            kind: kind.to_owned(),
            argument: argument.to_owned(),
            settings,
        })
    });

    header
}
