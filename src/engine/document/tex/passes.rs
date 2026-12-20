//! Rewrites of a display's TeX before it is set: numbered environments are
//! set starred, since beresta numbers equations itself, and the doubled row
//! breaks the source writes for breathing room become one break and the
//! profile's row gap. The cases are in `tests/conformance/`.

use crate::document::layout::units::Length;

/// Environments that number their rows in TeX, set starred instead.
const NUMBERED_ENVIRONMENTS: [&str; 4] = ["align", "equation", "gather", "alignat"];

/// `tex` with every numbered environment starred: `align` becomes `align*`.
#[must_use]
pub fn star_environments(tex: &str) -> String {
    let mut result = tex.to_owned();

    for name in NUMBERED_ENVIRONMENTS {
        for keyword in ["begin", "end"] {
            result = result.replace(
                &format!("\\{keyword}{{{name}}}"),
                &format!("\\{keyword}{{{name}*}}"),
            );
        }
    }

    result
}

/// `tex` with each run of two or more bare row breaks, `\\ \\`, made one
/// break followed by the gap once for every break after the first. An
/// empty gap leaves the TeX as written.
#[must_use]
pub fn apply_row_gap(tex: &str, gap: &str) -> String {
    let result = match Length::parse(gap) {
        Some(_) => {
            let mut result = String::with_capacity(tex.len());
            let mut rest = tex;
            while let Some(start) = rest.find("\\\\") {
                result.push_str(&rest[..start]);
                let (count, after) = count_breaks(&rest[start..]);
                if count >= 2 {
                    result.push_str("\\\\[");
                    result.push_str(&scaled(gap, count - 1));
                    result.push(']');
                    rest = after.trim_start();
                } else {
                    result.push_str("\\\\");
                    rest = &rest[start + 2..];
                }
            }
            result.push_str(rest);
            result
        }
        None => tex.to_owned(),
    };

    result
}

/// How many bare breaks open `text`, separated only by spaces, and the
/// text after them. A break followed by `[` carries its own gap: it is not
/// bare, and ends the run.
fn count_breaks(text: &str) -> (usize, &str) {
    let mut count = 0;
    let mut rest = text;

    while let Some(after) = (if count == 0 { rest } else { rest.trim_start() })
        .strip_prefix("\\\\")
        .filter(|after| !after.starts_with('['))
    {
        count += 1;
        rest = after;
    }

    (count, rest)
}

/// The gap times `factor`, in the gap's own unit: `0.5em` twice is `1em`.
fn scaled(gap: &str, factor: usize) -> String {
    let gap = gap.trim();
    let unit_start = gap
        .find(|character: char| character.is_ascii_alphabetic())
        .unwrap_or(gap.len());
    let amount: f32 = gap[..unit_start].trim().parse().unwrap_or(0.0);
    #[allow(clippy::cast_precision_loss, reason = "a run holds few breaks")]
    let total = amount * factor as f32;
    let number = format!("{total:.3}");

    format!(
        "{}{}",
        number.trim_end_matches('0').trim_end_matches('.'),
        &gap[unit_start..]
    )
}
