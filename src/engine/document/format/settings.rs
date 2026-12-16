//! Settings: the braces a construct carries, `{#handle  key = value, …}`.
//!
//! A group holds an optional handle, a name alone (`#gauss`: the construct
//! the settings sit on gives the kind), then TOML entries separated by commas
//! or line breaks, so it may run over several lines. The cases are in
//! `tests/conformance/settings-cases.json`.

use toml::Table;

/// A construct's settings: its handle, its values, and what was wrong with
/// them, if anything. Malformed settings leave the construct recognized.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    /// The name the construct goes by, without its kind.
    pub handle: Option<String>,
    /// The TOML values.
    pub values: Table,
    /// Why the settings could not be read, when they could not.
    pub error: Option<String>,
}

impl Settings {
    /// `later` laid over these: its handle and values win, the first error stays.
    #[must_use]
    pub fn laid_under(self, later: Self) -> Self {
        let mut values = self.values;
        values.extend(later.values);

        Self {
            handle: later.handle.or(self.handle),
            values,
            error: self.error.or(later.error),
        }
    }
}

/// Visits each character of `text` from `start` that is outside a TOML
/// string, with the bracket depth before it, until `visit` returns false.
fn walk(text: &str, start: usize, mut visit: impl FnMut(usize, char, usize) -> bool) {
    let mut depth: usize = 0;
    let mut quote: Option<char> = None;
    let mut is_escaped = false;
    let mut walking = true;

    for (position, character) in text[start..].char_indices() {
        if !walking {
            continue;
        }
        let position = start + position;

        match quote {
            Some(_) if is_escaped => is_escaped = false,
            Some('"') if character == '\\' => is_escaped = true,
            Some(open) if character == open => quote = None,
            Some(_) => {}
            None if matches!(character, '"' | '\'') => quote = Some(character),
            None => {
                walking = visit(position, character, depth);
                match character {
                    '{' | '[' => depth += 1,
                    '}' | ']' => depth = depth.saturating_sub(1),
                    _ => {}
                }
            }
        }
    }
}

/// The position just past the brace group that opens at `text[start]`, or
/// none when it never closes.
#[must_use]
pub fn group_end(text: &str, start: usize) -> Option<usize> {
    let mut end = None;
    walk(text, start, |position, character, depth| {
        if matches!(character, '}' | ']') && depth == 1 {
            end = Some(position + 1);
        }

        end.is_none()
    });

    end
}

/// The entries of a settings body, split at top-level commas and line breaks.
fn split_entries(body: &str) -> Vec<&str> {
    let mut cuts = Vec::new();
    walk(body, 0, |position, character, depth| {
        if depth == 0 && matches!(character, ',' | '\n') {
            cuts.push(position);
        }

        true
    });
    let mut entries = Vec::new();
    let mut start = 0;

    for cut in cuts.into_iter().chain(std::iter::once(body.len())) {
        let entry = body[start..cut].trim();
        if !entry.is_empty() {
            entries.push(entry);
        }
        start = cut + 1;
    }

    entries
}

/// The handle opening a settings body, `#name`, and the rest of the body.
fn take_handle(body: &str) -> (Option<String>, &str) {
    let name_length = body
        .strip_prefix('#')
        .filter(|name| name.starts_with(|character: char| character.is_ascii_alphabetic()))
        .map_or(0, |name| {
            name.find(|character: char| {
                !(character.is_ascii_alphanumeric() || matches!(character, '_' | '.' | '-'))
            })
            .unwrap_or(name.len())
        });
    let rest = &body[(name_length + 1).min(body.len())..];
    let ends_cleanly = rest.is_empty()
        || rest.starts_with(|character: char| character.is_whitespace() || character == ',');
    let taken = if name_length > 0 && ends_cleanly {
        (Some(body[1..=name_length].to_owned()), rest)
    } else {
        (None, body)
    };

    taken
}

/// Reads a whole group, braces included.
#[must_use]
pub fn parse_group(group: &str) -> Settings {
    let trimmed = group.trim();
    let body = trimmed
        .strip_prefix('{')
        .and_then(|inner| inner.strip_suffix('}'))
        .unwrap_or(trimmed)
        .trim();
    let (handle, rest) = take_handle(body);
    let rest =
        rest.trim_start_matches(|character: char| character.is_whitespace() || character == ',');
    let settings = if rest.starts_with('#') {
        Settings {
            error: Some(
                "a handle is a name alone, as #gauss: the construct gives the kind".to_owned(),
            ),
            ..Settings::default()
        }
    } else {
        match split_entries(rest).join("\n").parse::<Table>() {
            Ok(values) => Settings {
                handle,
                values,
                error: None,
            },
            Err(error) => Settings {
                error: Some(error.message().to_owned()),
                ..Settings::default()
            },
        }
    };

    settings
}

/// Settings from text opening with their `{`: the group up to the brace that
/// closes it, which must end its line.
#[must_use]
pub fn read_group(text: &str) -> Settings {
    let settings = match group_end(text, 0) {
        Some(end) => {
            let mut settings = parse_group(&text[..end]);
            let after = text[end..].split('\n').next().unwrap_or_default();
            if !after.trim().is_empty() {
                settings.error = Some("text after settings".to_owned());
            }

            settings
        }
        None => Settings {
            error: Some("settings never close".to_owned()),
            ..Settings::default()
        },
    };

    settings
}
