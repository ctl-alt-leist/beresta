//! The formatting lint: headings, figures, tables, and display equations
//! held to the house layout. A heading leaves its number to the profile; a
//! figure names its width; a table's pipes line up; the rows of an aligned
//! display break with `\\ \\`; a display holds one relation to a line, a
//! scope qualifier aside; and a display's source lines stay short. Each rule
//! is turned on or off in the profile's `[source.checks]`, and the three that
//! are mechanical, the heading's number, the table's columns, and the
//! doubled row break, are fixed by `fix`.

use std::ops::Range;

use toml::Value;

use crate::document::format::parse;
use crate::document::format::syntax::{SyntaxKind, SyntaxNode};
use crate::project::Profile;

/// Which rules are held, as the profile's `[source.checks]` sets them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each rule is a switch of its own, as the profile writes it"
)]
pub struct Rules {
    /// A heading does not write its own number, which the profile gives.
    pub heading_numbers: bool,
    /// A `::: figure` names its width.
    pub figure_width: bool,
    /// A table's pipes line up.
    pub table_columns: bool,
    /// The rows of an aligned display break with `\\ \\`.
    pub display_rows: bool,
    /// A display holds one relation to a line.
    pub display_relations: bool,
    /// The longest a display's source line runs, in characters; zero for
    /// no limit.
    pub display_line_length: usize,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            heading_numbers: true,
            figure_width: true,
            table_columns: true,
            display_rows: true,
            display_relations: true,
            display_line_length: 80,
        }
    }
}

impl Rules {
    /// The rules `profile` holds; a rule it does not set is held.
    #[must_use]
    pub fn from_profile(profile: &Profile) -> Self {
        let held = Self::default();
        let flag = |key: &str, default: bool| {
            profile
                .setting(&format!("source.checks.{key}"))
                .and_then(Value::as_bool)
                .unwrap_or(default)
        };
        let length = profile
            .setting("source.checks.display_line_length")
            .and_then(Value::as_integer)
            .and_then(|length| usize::try_from(length).ok())
            .unwrap_or(held.display_line_length);

        Self {
            heading_numbers: flag("heading_numbers", held.heading_numbers),
            figure_width: flag("figure_width", held.figure_width),
            table_columns: flag("table_columns", held.table_columns),
            display_rows: flag("display_rows", held.display_rows),
            display_relations: flag("display_relations", held.display_relations),
            display_line_length: length,
        }
    }
}

/// A place the source departs from the house layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// The line it is on, counted from one.
    pub line: usize,
    /// What is wrong, and what to do, in a sentence.
    pub message: String,
    /// Whether `fix` mends it.
    pub is_fixed: bool,
}

/// The places `source` departs from the layout `rules` hold, in order.
#[must_use]
pub fn findings(source: &str, rules: &Rules) -> Vec<Finding> {
    let tree = parse(source);
    let line_of = |offset: usize| crate::document::format::syntax::line_of(source, offset);
    let mut found = Vec::new();

    for block in blocks(&tree) {
        let span = block.span.start..block.span.end;
        match block.kind {
            SyntaxKind::AtxHeading(_)
                if rules.heading_numbers && written_number(source, block).is_some() =>
            {
                found.push(Finding {
                    line: line_of(span.start),
                    message: "the heading writes its own number; the profile numbers headings, \
                              and beresta format takes it out"
                        .to_owned(),
                    is_fixed: true,
                });
            }
            SyntaxKind::Directive
                if rules.figure_width && is_figure_without_width(source, block) =>
            {
                found.push(Finding {
                    line: line_of(span.start),
                    message: "the figure names no width; give it one, as :::{width = 0.8}"
                        .to_owned(),
                    is_fixed: false,
                });
            }
            SyntaxKind::Table
                if rules.table_columns && aligned_table(source, block) != source[span.clone()] =>
            {
                found.push(Finding {
                    line: line_of(span.start),
                    message: "the table's columns do not line up; beresta format aligns them"
                        .to_owned(),
                    is_fixed: true,
                });
            }
            SyntaxKind::BlockMath => {
                let tex = display_tex(source, block);
                if rules.display_rows {
                    found.extend(lone_breaks(source, &tex).into_iter().map(|at| {
                        Finding {
                            line: line_of(at),
                            message: "a row of the aligned display breaks with a lone \\\\; \
                                  beresta format doubles it to \\\\ \\\\"
                                .to_owned(),
                            is_fixed: true,
                        }
                    }));
                }
                if rules.display_relations && has_two_relations(&source[tex.clone()]) {
                    found.push(Finding {
                        line: line_of(span.start),
                        message: "the display sets two relations on one line; give each its own \
                                  row of an aligned block"
                            .to_owned(),
                        is_fixed: false,
                    });
                }
                if rules.display_line_length > 0 {
                    found.extend(long_display_lines(source, &tex, rules.display_line_length).into_iter().map(
                        |at| Finding {
                            line: line_of(at),
                            message: format!(
                                "a line of the display runs past {} characters; wrap it before an operator",
                                rules.display_line_length
                            ),
                            is_fixed: false,
                        },
                    ));
                }
            }
            _ => {}
        }
    }

    found
}

/// `source` with what `rules` can mend mended: headings' own numbers taken
/// out, tables aligned, and lone row breaks doubled. Nothing else changes.
#[must_use]
pub fn fix(source: &str, rules: &Rules) -> String {
    let tree = parse(source);
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();

    for block in blocks(&tree) {
        let span = block.span.start..block.span.end;
        match block.kind {
            SyntaxKind::AtxHeading(_) if rules.heading_numbers => {
                edits.extend(written_number(source, block).map(|number| (number, String::new())));
            }
            SyntaxKind::Table if rules.table_columns => {
                let aligned = aligned_table(source, block);
                if aligned != source[span.clone()] {
                    edits.push((span, aligned));
                }
            }
            SyntaxKind::BlockMath if rules.display_rows => {
                let tex = display_tex(source, block);
                edits.extend(
                    lone_breaks(source, &tex)
                        .into_iter()
                        .map(|at| (at + 2..at + 2, " \\\\".to_owned())),
                );
            }
            _ => {}
        }
    }
    edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut fixed = source.to_owned();
    for (range, text) in edits {
        fixed.replace_range(range, &text);
    }

    fixed
}

/// Every block of the note, those in lists and quotes too.
fn blocks(tree: &SyntaxNode) -> Vec<&SyntaxNode> {
    let mut found = Vec::new();
    for child in &tree.children {
        found.push(child);
        if matches!(
            child.kind,
            SyntaxKind::BulletList
                | SyntaxKind::OrderedList
                | SyntaxKind::ListItem
                | SyntaxKind::Blockquote
        ) {
            found.extend(blocks(child));
        }
    }

    found
}

// ============================================================================
// Headings
// ============================================================================

/// Where `heading` writes its own number, with the space after it: `2. `,
/// `2.1 `, `IV. `. A number is digits joined by periods, with at least one
/// period, so that a year is not taken for one, or a Roman numeral closed by
/// a period, and words follow it.
fn written_number(source: &str, heading: &SyntaxNode) -> Option<Range<usize>> {
    let marks_end = heading
        .child(SyntaxKind::HeadingMark)
        .map_or(heading.span.start, |mark| mark.span.end);
    let line = &source[marks_end..heading.span.end];
    let start = marks_end + (line.len() - line.trim_start().len());
    let text = &source[start..heading.span.end];
    let token = text.split_whitespace().next().unwrap_or("");
    let is_decimal = token.contains('.')
        && token
            .trim_end_matches('.')
            .split('.')
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()));
    let is_roman = token.len() > 1
        && token.ends_with('.')
        && token[..token.len() - 1]
            .chars()
            .all(|c| matches!(c, 'I' | 'V' | 'X' | 'L' | 'C'));
    let rest = text[token.len()..].trim_start();
    let has_words = rest.chars().next().is_some_and(char::is_alphabetic);
    let end = heading.span.end - rest.len();

    ((is_decimal || is_roman) && has_words).then_some(start..end)
}

// ============================================================================
// Figures
// ============================================================================

/// Whether `directive` is a figure that sets no width, in its opening line
/// or its closing settings.
fn is_figure_without_width(source: &str, directive: &SyntaxNode) -> bool {
    let header = directive
        .child(SyntaxKind::DirectiveHeader)
        .map_or("", |header| &source[header.span.start..header.span.end]);
    let is_figure = header
        .trim_start_matches(':')
        .split_whitespace()
        .next()
        .is_some_and(|kind| kind == "figure");
    let settings = directive
        .children_of(SyntaxKind::Settings)
        .any(|settings| source[settings.span.start..settings.span.end].contains("width"));

    is_figure && !header.contains("width") && !settings
}

// ============================================================================
// Tables
// ============================================================================

/// `table` with its columns padded so its pipes line up, each row opening
/// and closing with a pipe.
fn aligned_table(source: &str, table: &SyntaxNode) -> String {
    let cells_of = |row: &SyntaxNode| -> Vec<String> {
        row.children_of(SyntaxKind::TableCell)
            .map(|cell| source[cell.span.start..cell.span.end].trim().to_owned())
            .collect()
    };
    let header = table
        .child(SyntaxKind::TableHeader)
        .map_or_else(Vec::new, cells_of);
    let delimiter: Vec<String> =
        table
            .child(SyntaxKind::TableDelimiter)
            .map_or_else(Vec::new, |row| {
                source[row.span.start..row.span.end]
                    .trim()
                    .trim_matches('|')
                    .split('|')
                    .map(|cell| cell.trim().to_owned())
                    .collect()
            });
    let rows: Vec<Vec<String>> = table
        .children_of(SyntaxKind::TableRow)
        .map(cells_of)
        .collect();
    let columns = header.len().max(delimiter.len());
    let width = |column: usize| {
        std::iter::once(&header)
            .chain(&rows)
            .filter_map(|row| row.get(column))
            .map(|cell| cell.chars().count())
            .chain([3])
            .max()
            .unwrap_or(3)
    };
    let widths: Vec<usize> = (0..columns).map(width).collect();
    let line = |cells: &[String]| {
        let padded: Vec<String> = widths
            .iter()
            .enumerate()
            .map(|(column, width)| {
                let cell = cells.get(column).map_or("", String::as_str);
                format!("{cell}{}", " ".repeat(width - cell.chars().count()))
            })
            .collect();
        format!("| {} |", padded.join(" | "))
    };
    let rule: Vec<String> = widths
        .iter()
        .enumerate()
        .map(|(column, width)| {
            let marks = delimiter.get(column).map_or("", String::as_str);
            let (left, right) = (marks.starts_with(':'), marks.ends_with(':'));
            let dashes = width - usize::from(left) - usize::from(right);
            format!(
                "{}{}{}",
                if left { ":" } else { "" },
                "-".repeat(dashes),
                if right { ":" } else { "" }
            )
        })
        .collect();
    let mut lines = vec![line(&header), format!("| {} |", rule.join(" | "))];
    lines.extend(rows.iter().map(|row| line(row)));

    lines.join("\n")
}

// ============================================================================
// Displays
// ============================================================================

/// The span of a display's TeX, between its `$$` marks.
fn display_tex(source: &str, display: &SyntaxNode) -> Range<usize> {
    let marks: Vec<&SyntaxNode> = display.children_of(SyntaxKind::MathMark).collect();
    let from = marks
        .first()
        .map_or(display.span.start, |mark| mark.span.end);
    let to = marks
        .get(1)
        .map_or(display.span.end, |mark| mark.span.start);

    from..to.max(from).min(source.len())
}

/// The environments whose rows the house layout breaks with `\\ \\`.
const ALIGNED: [&str; 7] = [
    "aligned", "align", "align*", "gathered", "gather", "gather*", "split",
];

/// Where each `\\` of `tex` that breaks a row of an aligned environment
/// stands alone: not beside another `\\`, not before the environment's end,
/// and not carrying a spacing argument.
fn lone_breaks(source: &str, tex: &Range<usize>) -> Vec<usize> {
    let text = &source[tex.clone()];
    let mut stack: Vec<&str> = Vec::new();
    let mut breaks = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        if let Some(name) = rest
            .strip_prefix("\\begin{")
            .and_then(|rest| rest.split('}').next())
        {
            stack.push(name);
            at += "\\begin{".len() + name.len() + 1;
        } else if let Some(name) = rest
            .strip_prefix("\\end{")
            .and_then(|rest| rest.split('}').next())
        {
            stack.pop();
            at += "\\end{".len() + name.len() + 1;
        } else if rest.starts_with("\\\\") {
            let before = text[..at].trim_end();
            let after = text[at + 2..].trim_start();
            let is_paired = before.ends_with("\\\\") || after.starts_with("\\\\");
            let is_last = after.starts_with("\\end{");
            let is_spaced = after.starts_with('[');
            let is_aligned = stack.last().is_some_and(|name| ALIGNED.contains(name));
            if is_aligned && !is_paired && !is_last && !is_spaced {
                breaks.push(tex.start + at);
            }
            at += 2;
        } else if let Some(command) = rest.strip_prefix('\\') {
            // A command such as `\,` is passed whole, so its backslash is
            // never read as half of a row break.
            at += 1 + command.chars().next().map_or(0, char::len_utf8);
        } else {
            at += rest.chars().next().map_or(1, char::len_utf8);
        }
    }

    breaks
}

/// The relations a display may set.
const RELATIONS: [&str; 11] = [
    "=", "<", ">", "\\leq", "\\geq", "\\le ", "\\ge ", "\\neq", "\\approx", "\\sim", "\\equiv",
];

/// The arrows that join two relations into one statement, one following
/// from the other.
const IMPLICATIONS: [&str; 6] = [
    "\\Longrightarrow",
    "\\Rightarrow",
    "\\implies",
    "\\iff",
    "\\Longleftrightarrow",
    "\\Leftrightarrow",
];

/// Whether a display with no aligned rows sets a second relation after a
/// `\quad` or `\qquad`, other than a scope qualifier: a `\text{…}` clause,
/// or an index running over values (`n = 0, 1, 2, \ldots`). Relations
/// joined by an arrow, one implying the other, are one statement.
fn has_two_relations(tex: &str) -> bool {
    let has_rows = ALIGNED
        .iter()
        .any(|name| tex.contains(&format!("\\begin{{{name}}}")));
    let is_implication = IMPLICATIONS.iter().any(|arrow| tex.contains(arrow));
    let pieces: Vec<&str> = tex
        .split("\\qquad")
        .flat_map(|piece| piece.split("\\quad"))
        .collect();
    let is_relation = |piece: &str| RELATIONS.iter().any(|relation| piece.contains(relation));
    let is_qualifier = |piece: &str| {
        let piece = piece.trim().trim_start_matches(',').trim();
        let value = piece.split_once('=').map_or("", |(_, value)| value).trim();
        piece.starts_with("\\text")
            || piece.starts_with("\\mathrm{for")
            || value.starts_with(|first: char| first.is_ascii_digit())
            || piece.contains("\\ldots")
            || piece.contains("\\dots")
            || piece.contains("\\in")
    };

    !has_rows
        && !is_implication
        && pieces.first().is_some_and(|first| is_relation(first))
        && pieces[1..]
            .iter()
            .any(|piece| is_relation(piece) && !is_qualifier(piece))
}

/// Where each source line of a display's TeX longer than `length`
/// characters starts.
fn long_display_lines(source: &str, tex: &Range<usize>, length: usize) -> Vec<usize> {
    let mut at = tex.start;
    let mut long = Vec::new();
    for line in source[tex.clone()].split('\n') {
        if line.chars().count() > length {
            long.push(at);
        }
        at += line.len() + 1;
    }

    long
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(source: &str) -> Vec<(usize, bool)> {
        findings(source, &Rules::default())
            .into_iter()
            .map(|finding| (finding.line, finding.is_fixed))
            .collect()
    }

    #[test]
    fn a_heading_that_writes_its_own_number_is_found_and_the_number_taken_out() {
        let source = "# 1. Title\n\n## 2. The Model\n\n### 2.1 Its Parts\n\n## IV. Later\n\n\
                      ## 1999 Was a Year\n\n## 3.5\n\n## Plain\n\n## I am\n";
        let rules = Rules::default();
        let lines: Vec<usize> = findings(source, &rules)
            .iter()
            .map(|finding| finding.line)
            .collect();
        assert_eq!(lines, [1, 3, 5, 7]);
        assert_eq!(
            fix(source, &rules),
            "# Title\n\n## The Model\n\n### Its Parts\n\n## Later\n\n\
             ## 1999 Was a Year\n\n## 3.5\n\n## Plain\n\n## I am\n"
        );
        let off = Rules {
            heading_numbers: false,
            ..rules
        };
        assert_eq!(findings(source, &off), []);
        assert_eq!(fix(source, &off), source);
    }

    #[test]
    fn a_figure_names_its_width_on_its_closing_line_or_its_opening_one() {
        let source = "::: figure a.svg\n\nA caption.\n\n:::\n\n::: figure b.svg\n\nB.\n\n:::{width = 0.8}\n\n\
                      ::: figure c.svg {width = 0.5}\n\nC.\n\n:::\n\n::: note\n\nNot a figure.\n\n:::\n";
        assert_eq!(lines(source), [(1, false)]);
    }

    #[test]
    fn a_table_is_aligned_with_its_rule_keeping_each_columns_alignment() {
        let source = "Before.\n\n| a | b |\n|:-|-:|\n| long cell | $x$ |\n| y |\n\nAfter.\n";
        assert_eq!(lines(source), [(3, true)]);
        let fixed = fix(source, &Rules::default());
        assert_eq!(
            fixed,
            "Before.\n\n| a         | b   |\n| :-------- | --: |\n| long cell | $x$ |\n| y         |     |\n\nAfter.\n"
        );
        assert_eq!(lines(&fixed), []);
    }

    #[test]
    fn a_lone_row_break_in_an_aligned_display_is_doubled_and_a_matrix_left_alone() {
        let source = "$$\n\\begin{aligned}\na &= b \\\\\nc &= \\begin{pmatrix} 1 \\\\ 2 \\end{pmatrix} \\\\ \\\\\n\
                      e &= f \\\\[2pt]\ng &= h \\\\\n\\end{aligned}\n$$\n";
        assert_eq!(lines(source), [(3, true)]);
        let fixed = fix(source, &Rules::default());
        assert!(fixed.contains("a &= b \\\\ \\\\\nc"), "{fixed}");
        assert!(fixed.contains("1 \\\\ 2"), "{fixed}");
        assert_eq!(lines(&fixed), []);
    }

    #[test]
    fn two_relations_on_a_line_are_reported_and_a_scope_qualifier_is_not() {
        let crowded = "$$\nA = B, \\qquad C \\geq 0\n$$\n";
        let ranged = "$$\nE_n = \\hbar ω, \\qquad n = 0, 1, 2, \\ldots\n$$\n";
        let scoped = "$$\nu(x) = 0 \\quad \\text{for } x \\in ∂Ω\n$$\n";
        let implied = "$$\ne^{2π i n} = 1 \\quad \\Longrightarrow \\quad q = n \\, e\n$$\n";
        let rows = "$$\n\\begin{aligned}\nA &= B \\\\ \\\\\nC &\\geq 0\n\\end{aligned}\n$$\n";
        assert_eq!(lines(crowded), [(1, false)]);
        assert_eq!(lines(ranged), []);
        assert_eq!(lines(scoped), []);
        assert_eq!(lines(implied), []);
        assert_eq!(lines(rows), []);
    }

    #[test]
    fn a_long_display_line_is_reported_and_each_rule_can_be_turned_off() {
        let long = format!(
            "Text.\n\n$$\nW = {}\n$$\n\n::: figure a.svg\n\nA.\n\n:::\n",
            "x + ".repeat(25)
        );
        assert_eq!(lines(&long), [(4, false), (7, false)]);
        let quiet = Rules {
            figure_width: false,
            display_line_length: 0,
            ..Rules::default()
        };
        assert_eq!(findings(&long, &quiet), []);
        assert_eq!(fix(&long, &quiet), long);
    }

    #[test]
    fn the_profile_turns_each_rule_off_or_sets_the_length() {
        let mut profile = Profile::defaults();
        assert_eq!(Rules::from_profile(&profile), Rules::default());
        let checks: toml::Table = toml::from_str(
            "heading_numbers = false\nfigure_width = false\ntable_columns = false\n\
             display_rows = false\ndisplay_relations = false\ndisplay_line_length = 100\n",
        )
        .expect("the checks parse");
        profile
            .settings
            .get_mut("source")
            .and_then(Value::as_table_mut)
            .expect("the source table")
            .insert("checks".to_owned(), Value::Table(checks));
        let rules = Rules::from_profile(&profile);
        assert_eq!(
            rules,
            Rules {
                heading_numbers: false,
                figure_width: false,
                table_columns: false,
                display_rows: false,
                display_relations: false,
                display_line_length: 100,
            }
        );
    }

    #[test]
    fn a_display_in_a_list_item_is_held_to_the_layout_too() {
        let source = "- An item:\n\n  $$\n  A = B, \\qquad C = D\n  $$\n";
        assert_eq!(lines(source), [(3, false)]);
    }
}
