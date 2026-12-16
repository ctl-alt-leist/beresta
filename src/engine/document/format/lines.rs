//! Lines and segments: the source as the block parser and the inline parser
//! see it. A container (a quote, a list item) strips its markers from its
//! lines, and the stripped lines are still slices of the note, so every span
//! found inside them is a span of the note.

/// One line of the source, without its line break, possibly with a
/// container's markers stripped from its front.
#[derive(Clone, Copy, Debug)]
pub struct Line<'a> {
    /// The line's text.
    pub text: &'a str,
    /// Where the text starts in the note.
    pub offset: usize,
}

impl<'a> Line<'a> {
    /// The lines of `source`, each with its offset.
    #[must_use]
    pub fn split(source: &'a str) -> Vec<Self> {
        let mut lines = Vec::new();
        let mut offset = 0;

        for text in source.split('\n') {
            lines.push(Self { text, offset });
            offset += text.len() + 1;
        }

        lines
    }

    /// Where the line ends in the note.
    #[must_use]
    pub fn end(self) -> usize {
        self.offset + self.text.len()
    }

    /// Whether the line holds only spaces and tabs.
    #[must_use]
    pub fn is_blank(self) -> bool {
        self.text.trim().is_empty()
    }

    /// The width of the line's leading spaces, a tab counting as four.
    #[must_use]
    pub fn indent(self) -> usize {
        indent_width(self.text)
    }

    /// The line from byte `start` of its text.
    #[must_use]
    pub fn from(self, start: usize) -> Self {
        let start = start.min(self.text.len());

        Self {
            text: &self.text[start..],
            offset: self.offset + start,
        }
    }

    /// The line without its leading spaces and tabs.
    #[must_use]
    pub fn trimmed(self) -> Self {
        let start = self.text.len() - self.text.trim_start().len();

        self.from(start)
    }

    /// The line without up to `width` columns of leading spaces.
    #[must_use]
    pub fn dedented(self, width: usize) -> Self {
        let mut columns = 0;
        let mut start = 0;
        // Once a character does not fit, none after it is taken.
        let mut consumed = 0;

        for character in self
            .text
            .chars()
            .take_while(|character| matches!(character, ' ' | '\t'))
        {
            let character_width = if character == '\t' { 4 } else { 1 };

            if start == consumed && columns + character_width <= width {
                columns += character_width;
                start += character.len_utf8();
            }
            consumed += character.len_utf8();
        }

        self.from(start)
    }
}

/// The width of the leading spaces of `text`, a tab counting as four.
#[must_use]
pub fn indent_width(text: &str) -> usize {
    text.chars()
        .take_while(|character| matches!(character, ' ' | '\t'))
        .map(|character| if character == '\t' { 4 } else { 1 })
        .sum()
}

/// Inline text gathered from several lines: their texts joined by line
/// breaks, with a map from each position back to the note.
#[derive(Clone, Debug)]
pub struct Segments {
    /// The joined text.
    pub text: String,
    /// For each line, where it starts in the joined text and in the note.
    starts: Vec<(usize, usize)>,
}

impl Segments {
    /// The text of `lines`, joined.
    #[must_use]
    pub fn new(lines: &[Line<'_>]) -> Self {
        let mut text = String::new();
        let mut starts = Vec::with_capacity(lines.len());

        for (position, line) in lines.iter().enumerate() {
            if position > 0 {
                text.push('\n');
            }
            starts.push((text.len(), line.offset));
            text.push_str(line.text);
        }

        Self { text, starts }
    }

    /// The position in the note of `position` in the joined text.
    #[must_use]
    pub fn to_source(&self, position: usize) -> usize {
        let line = self
            .starts
            .partition_point(|(start, _)| *start <= position)
            .saturating_sub(1);
        let (joined_start, source_start) = self.starts.get(line).copied().unwrap_or((0, 0));

        source_start + (position - joined_start)
    }
}
