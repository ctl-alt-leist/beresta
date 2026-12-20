//! Prints the words, one to a line on standard input, that beresta's English
//! dictionary alone does not take as spelled rightly: the harvest of the
//! default lexicon keeps only these. A line may carry its endings after a
//! slash, as a lexicon's does; the word before the slash is checked.

use std::io::{self, BufRead, Write};

const ENGLISH_AFFIXES: &str = include_str!("../../../assets/dictionaries/en-US.aff");
const ENGLISH_WORDS: &str = include_str!("../../../assets/dictionaries/en-US.dic");

fn main() -> io::Result<()> {
    let dictionary = spellbook::Dictionary::new(ENGLISH_AFFIXES, ENGLISH_WORDS)
        .map_err(|error| io::Error::other(error.to_string()))?;
    let mut output = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line?;
        let word = line.split('/').next().unwrap_or_default().trim();
        if !word.is_empty() && !dictionary.check(word) {
            writeln!(output, "{line}")?;
        }
    }

    Ok(())
}
