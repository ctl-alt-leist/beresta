//! Issues: problems worth reporting that do not stop the work, such as a
//! profile key beresta does not read or a citation the bibliography lacks.

use std::fmt;

/// A problem found in a file, reported to the writer without stopping the work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    /// Where the problem is: a file, as the writer knows it.
    pub origin: String,
    /// What the problem is, in a sentence.
    pub message: String,
}

impl Issue {
    /// An issue in `origin`.
    pub fn new(origin: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            origin: origin.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for Issue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.origin, self.message)
    }
}
