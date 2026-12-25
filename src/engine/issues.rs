//! Issues: problems worth reporting that do not stop the work, such as a
//! profile key beresta does not read or a citation the bibliography lacks.

use std::fmt;

/// A problem found in a file, reported to the writer without stopping the work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    /// Where the problem is: a file, as the writer knows it.
    pub origin: String,
    /// The line of `origin` it is on, counted from 1, when it is on one.
    pub line: Option<usize>,
    /// What the problem is, in a sentence.
    pub message: String,
}

impl Issue {
    /// An issue in `origin`.
    pub fn new(origin: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            origin: origin.into(),
            line: None,
            message: message.into(),
        }
    }

    /// An issue on `line` of `origin`, counted from 1.
    pub fn at(origin: impl Into<String>, line: usize, message: impl Into<String>) -> Self {
        Self {
            line: Some(line),
            ..Self::new(origin, message)
        }
    }
}

impl fmt::Display for Issue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(formatter, "{}:{line}: {}", self.origin, self.message),
            None => write!(formatter, "{}: {}", self.origin, self.message),
        }
    }
}
