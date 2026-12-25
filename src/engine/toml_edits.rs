//! Changes to TOML files the writer also edits by hand, such as `+document.toml` and a
//! library's catalog. A key is set where it stands, and every other key, comment, and space
//! is kept as written, so a change made here reads in the file as if made by hand.

use toml_edit::{ArrayOfTables, DocumentMut, Item, Key, Table, Value};

pub use toml_edit::TomlError;

/// Where a key a table lacks is put.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place<'a> {
    /// First in the table.
    First,
    /// Just after this key, or last when the table lacks it too.
    After(&'a str),
}

/// `text` read as a document to change.
///
/// # Errors
///
/// The text is not TOML.
pub fn document(text: &str) -> Result<DocumentMut, TomlError> {
    text.parse()
}

/// The table `name` of `document`, made first among its tables when it has none; none when
/// `name` is something other than a table, such as an inline table or a value.
pub fn table<'a>(document: &'a mut DocumentMut, name: &str) -> Option<&'a mut Table> {
    if !document.contains_key(name) {
        let mut made = Table::new();
        // Tables read from the text stand at 0 and after, so this comes before them all.
        made.set_position(Some(-1));
        document.insert(name, Item::Table(made));
    }

    document.get_mut(name).and_then(Item::as_table_mut)
}

/// Sets `key` to `value` in `table`: where it stands when it is there, what is written beside
/// it kept; in the place of the first of `former` the table has, which it replaces; or else
/// at `place`.
pub fn set(table: &mut Table, key: &str, value: impl Into<Value>, former: &[&str], place: Place) {
    let mut value: Value = value.into();
    let order: Vec<String> = table.iter().map(|(name, _)| name.to_owned()).collect();
    let at = |name: &str| order.iter().position(|one| one == name);
    if let Some(Item::Value(standing)) = table.get_mut(key) {
        // Replaced where it stands, so the key keeps how it is written too.
        *value.decor_mut() = standing.decor().clone();
        *standing = value;
    } else {
        let replaced = former.iter().find_map(|name| at(name).map(|n| (n, *name)));
        // Every key standing keeps its order, at an even rank; the new key takes the odd rank
        // just after the one it follows, or the rank of the key it replaces.
        let rank = match (replaced, place) {
            (Some((n, _)), _) => 2 * n + 2,
            (None, Place::After(name)) => at(name).map_or(usize::MAX, |n| 2 * n + 3),
            (None, Place::First) => 0,
        };
        let written = replaced.and_then(|(_, name)| table.key(name)).map_or_else(
            || Key::new(key),
            |was| Key::new(key).with_leaf_decor(was.leaf_decor().clone()),
        );
        if let Some((_, name)) = replaced {
            table.remove(name);
        }
        table.insert_formatted(&written, Item::Value(value));
        let rank_of = |name: &str| {
            if name == key {
                rank
            } else {
                at(name).map_or(usize::MAX - 1, |n| 2 * n + 2)
            }
        };
        table.sort_values_by(|one, _, other, _| rank_of(one.get()).cmp(&rank_of(other.get())));
    }
}

/// The entry of the array of tables `array` whose `key` holds the text `value`, however the
/// key is written.
#[must_use]
pub fn entry<'a>(
    document: &'a DocumentMut,
    array: &str,
    key: &str,
    value: &str,
) -> Option<&'a Table> {
    document
        .get(array)
        .and_then(Item::as_array_of_tables)
        .and_then(|entries| {
            entries
                .iter()
                .find(|entry| entry.get(key).and_then(Item::as_str) == Some(value))
        })
}

/// The entry of the array of tables `array` whose `key` holds the text `value`, to change.
pub fn entry_mut<'a>(
    document: &'a mut DocumentMut,
    array: &str,
    key: &str,
    value: &str,
) -> Option<&'a mut Table> {
    document
        .get_mut(array)
        .and_then(Item::as_array_of_tables_mut)
        .and_then(|entries| {
            entries
                .iter_mut()
                .find(|entry| entry.get(key).and_then(Item::as_str) == Some(value))
        })
}

/// `entry` written alone as an entry of the array of tables `array`, from its header on: its
/// keys and what is written among them, without what stands before the header.
#[must_use]
pub fn written_alone(array: &str, entry: &Table) -> String {
    // A copy, made into a document of its own to be written.
    let mut alone = entry.clone();
    alone.decor_mut().clear();
    alone.set_position(None);
    let mut entries = ArrayOfTables::new();
    entries.push(alone);
    let mut document = DocumentMut::new();
    document.insert(array, Item::ArrayOfTables(entries));

    document.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` with `key` set to `value` in its table `name`.
    fn with(
        text: &str,
        name: &str,
        key: &str,
        value: &str,
        former: &[&str],
        place: Place,
    ) -> String {
        let mut document = document(text).expect("TOML");
        let table = table(&mut document, name).expect("a table");
        set(table, key, value, former, place);

        document.to_string()
    }

    #[test]
    fn a_key_is_set_where_it_stands_with_what_is_written_beside_it() {
        let text =
            "# The paper.\n[document]\ntitle = \"Old\"   # as filed\nprofile = \"article\"\n";
        assert_eq!(
            with(text, "document", "title", "New", &[], Place::First),
            "# The paper.\n[document]\ntitle = \"New\"   # as filed\nprofile = \"article\"\n"
        );
        assert_eq!(
            with(
                "[document]\ntitle=\"Old\"\n",
                "document",
                "title",
                "New",
                &[],
                Place::First
            ),
            "[document]\ntitle=\"New\"\n",
            "the key kept as written"
        );
    }

    #[test]
    fn a_key_missing_goes_first_after_another_or_in_place_of_a_former_name() {
        let text = "[document]\nprofile = \"article\"\n";
        assert_eq!(
            with(text, "document", "title", "T", &[], Place::First),
            "[document]\ntitle = \"T\"\nprofile = \"article\"\n"
        );
        let entry = "[[papers]]\nhandle = \"a\"\nyear = 1\n";
        let mut document = document(entry).expect("TOML");
        let papers = document["papers"].as_array_of_tables_mut().expect("papers");
        let first = papers.get_mut(0).expect("an entry");
        set(
            first,
            "file",
            "a.pdf",
            &["file_name"],
            Place::After("handle"),
        );
        assert_eq!(
            document.to_string(),
            "[[papers]]\nhandle = \"a\"\nfile = \"a.pdf\"\nyear = 1\n"
        );
        let old = "[[papers]]\nhandle = \"a\"\nyear = 1\nfile_name = \"old.pdf\"\n";
        let mut document = super::document(old).expect("TOML");
        let first = document["papers"]
            .as_array_of_tables_mut()
            .and_then(|papers| papers.get_mut(0))
            .expect("an entry");
        set(
            first,
            "file",
            "a.pdf",
            &["file_name"],
            Place::After("handle"),
        );
        assert_eq!(
            document.to_string(),
            "[[papers]]\nhandle = \"a\"\nyear = 1\nfile = \"a.pdf\"\n"
        );
    }

    #[test]
    fn a_table_missing_is_made_first_and_one_written_inline_is_left_alone() {
        assert_eq!(
            with(
                "[names]\npattern = \"p\"\n",
                "document",
                "title",
                "T",
                &[],
                Place::First
            ),
            "[document]\ntitle = \"T\"\n[names]\npattern = \"p\"\n"
        );
        let mut inline = document("document = { title = \"T\" }\n").expect("TOML");
        assert!(table(&mut inline, "document").is_none());
    }

    #[test]
    fn an_entry_is_found_by_what_its_key_holds_and_written_alone() {
        let text = "[[papers]]\nhandle = \"a\"\n\n# The second.\n[[papers]]\nhandle=\"b\"  # spaced so\nyear = 2\n";
        let mut document = document(text).expect("TOML");
        let found = entry(&document, "papers", "handle", "b").expect("found");
        assert_eq!(
            written_alone("papers", found),
            "[[papers]]\nhandle=\"b\"  # spaced so\nyear = 2\n"
        );
        assert!(entry(&document, "papers", "handle", "c").is_none());
        let changed = entry_mut(&mut document, "papers", "handle", "a").expect("found");
        set(changed, "year", 1, &[], Place::After("handle"));
        assert_eq!(
            document.to_string(),
            "[[papers]]\nhandle = \"a\"\nyear = 1\n\n# The second.\n[[papers]]\nhandle=\"b\"  # spaced so\nyear = 2\n"
        );
    }
}
