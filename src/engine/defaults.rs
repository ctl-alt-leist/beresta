//! The built-in defaults, embedded from `assets/defaults/` so that the engine
//! carries exactly one copy of them and every program reads the same values.

use std::sync::LazyLock;

use toml::Table;

/// The default profile: every key a profile may set, with its default.
pub const PROFILE: &str = include_str!("../../assets/defaults/profile.toml");

/// The prefix that names a built-in preset where a profile extends one.
pub const PRESET_PREFIX: &str = "pinax:";

/// The built-in presets, by the name a profile extends them with.
const PRESETS: [(&str, &str); 2] = [
    (
        "jhep",
        include_str!("../../assets/defaults/profiles/jhep.toml"),
    ),
    (
        "physical-review",
        include_str!("../../assets/defaults/profiles/physical-review.toml"),
    ),
];

/// The default profile, parsed once.
pub static PROFILE_TABLE: LazyLock<Table> = LazyLock::new(|| {
    PROFILE
        .parse()
        .expect("the embedded default profile is valid TOML, as a test checks")
});

/// The text of the built-in preset called `name`, if there is one.
#[must_use]
pub fn preset(name: &str) -> Option<&'static str> {
    let found = PRESETS
        .iter()
        .find(|(preset_name, _)| *preset_name == name)
        .map(|(_, text)| *text);

    found
}

/// The names of the built-in presets.
pub fn preset_names() -> impl Iterator<Item = &'static str> {
    PRESETS.iter().map(|(name, _)| *name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_profile_parses() {
        let table = &*PROFILE_TABLE;

        assert!(table.contains_key("typography"));
        assert!(table.contains_key("bibliography"));
    }

    #[test]
    fn every_preset_parses() {
        for name in preset_names() {
            let text = preset(name).unwrap_or_default();

            assert!(text.parse::<Table>().is_ok(), "pinax:{name} is valid TOML");
        }
    }
}
