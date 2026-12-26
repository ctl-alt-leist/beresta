use super::*;

fn rules(text: &str) -> SyncRules {
    SyncRules::parse(text).expect("rules")
}

fn says(rule: Option<Rule>) -> Option<String> {
    rule.map(|rule| rule.to_string())
}

#[test]
fn a_pattern_matches_names_with_star_for_any_run_and_case_ignored() {
    assert!(matches("*.npy", "run.npy"));
    assert!(matches("*.npy", "RUN.NPY"));
    assert!(matches("draft-*", "draft-2"));
    assert!(matches("a*b*c", "a-x-b-y-c"));
    assert!(matches("Thumbs.db", "thumbs.db"));
    assert!(!matches("*.npy", "run.npy.txt"));
    assert!(!matches("a*b*c", "a-c-b"));
    assert!(!matches("draft-*", "x"), "shorter than the start");
    assert!(!matches("ab*ba", "aba"), "the ends may not overlap");
    assert!(!matches("build", "builds"));
}

#[test]
fn the_built_in_rules_leave_out_what_tools_make_and_data_anywhere() {
    let rules = SyncRules::default();
    assert_eq!(
        says(rules.left_out("+code/vortex.cpython-313.pyc", None)),
        Some("built in: made by a tool, *.pyc".to_owned())
    );
    assert_eq!(
        says(rules.left_out("1. Intro/run.npy", None)),
        Some("built in: data, *.npy".to_owned())
    );
    assert_eq!(
        rules.left_out("CLAUDE.md", None),
        None,
        "read on every device"
    );
    assert_eq!(rules.left_out("AGENTS.md", None), None);
    assert_eq!(rules.left_out("1. Intro/Fibers.md", None), None);
    assert_eq!(rules.left_out("+code/vortex.py", Some(1)), None);
    assert_eq!(
        says(rules.left_out("+code/gauge/__pycache__", None)),
        Some("built in: made by a tool, __pycache__".to_owned())
    );
    assert_eq!(rules.left_out("+code/gauge/__init__.py", Some(1)), None);
}

#[test]
fn a_toolchain_s_folders_are_left_out_only_within_a_package() {
    let rules = SyncRules::default();
    assert_eq!(
        rules.left_out("+figures/build/a.svg", None),
        None,
        "the writer's own"
    );
    assert_eq!(
        says(rules.left_out("+code/build/lib.py", Some(1))),
        Some("built in: a package's toolchain, build".to_owned())
    );
    assert_eq!(
        rules.left_out("+code/build", Some(1)),
        Some(Rule::BuiltIn(within_package("build")))
    );
    assert_eq!(
        rules.left_out("build/x", Some(1)),
        None,
        "the package's own folder is above it"
    );
}

#[test]
fn leave_takes_out_exact_paths_and_names_anywhere() {
    let rules =
        rules("[leave]\npaths = [\"+code/results/\", \"./notes.txt\"]\nnames = [\"*.csv\"]\n");
    assert_eq!(
        says(rules.left_out("+code/results/a/b.txt", None)),
        Some("leave.paths: +code/results".to_owned())
    );
    assert_eq!(
        says(rules.left_out("notes.txt", None)),
        Some("leave.paths: notes.txt".to_owned())
    );
    assert_eq!(
        rules.left_out("+code/results-old/a", None),
        None,
        "a path is a place, not a start"
    );
    assert_eq!(
        says(rules.left_out("+data/table.csv", None)),
        Some("leave.names: *.csv".to_owned())
    );
}

#[test]
fn keep_beats_leave_and_the_built_in_rules() {
    let rules = rules(
        "[leave]\npaths = [\"+code/results\"]\n\n[keep]\npaths = [\"+code/results/final.txt\", \"+code/hydrogen.npy\"]\nnames = [\"keep-*\"]\n",
    );
    assert_eq!(rules.left_out("+code/results/final.txt", None), None);
    assert!(rules.left_out("+code/results/other.txt", None).is_some());
    assert_eq!(rules.left_out("+code/hydrogen.npy", None), None);
    assert!(rules.left_out("+code/helium.npy", None).is_some());
    assert_eq!(
        rules.left_out("+data/keep-me/run.npy", None),
        None,
        "a kept folder keeps all in it"
    );
    let overriding = SyncRules::parse("[keep]\nnames = [\"*.npy\"]\n").expect("rules");
    assert_eq!(
        overriding.left_out("+code/run.npy", None),
        None,
        "a built-in rule overridden"
    );
    assert!(rules.reaches_into("+code/results"));
    assert!(!rules.reaches_into("+code/result"));
    assert!(!rules.reaches_into("+code/venv"));
}

#[test]
fn a_pattern_among_the_paths_or_a_place_among_the_names_is_refused() {
    assert!(matches!(
        SyncRules::parse("[leave]\npaths = [\"+code/*.npy\"]\n"),
        Err(RulesError::PatternInPath(_))
    ));
    assert!(matches!(
        SyncRules::parse("[keep]\nnames = [\"+code/run.npy\"]\n"),
        Err(RulesError::PathInName(_))
    ));
    assert!(
        matches!(
            SyncRules::parse("[leave]\npath = [\"x\"]\n"),
            Err(RulesError::Parse { .. })
        ),
        "a misspelled key is refused, not ignored"
    );
    assert_eq!(SyncRules::parse("").expect("rules"), SyncRules::default());
}

#[test]
fn a_folder_is_a_package_by_its_manifest_and_found_on_disk() {
    let folder = tempfile::tempdir().expect("a folder");
    let root = folder.path();
    fs::create_dir_all(root.join("+code/build")).expect("made");
    fs::create_dir_all(root.join("+figures/build")).expect("made");
    assert!(!is_package(&root.join("+code")));
    fs::write(root.join("+code/pyproject.toml"), "").expect("written");
    assert!(is_package(&root.join("+code")));
    let rules = SyncRules::default();
    assert!(rules.left_out_at(root, "+code/build/lib.py").is_some());
    assert_eq!(rules.left_out_at(root, "+figures/build/a.svg"), None);
    assert_eq!(rules.left_out_at(root, "+code/run.py"), None);
}

#[test]
fn a_project_without_the_file_has_the_built_in_rules_alone() {
    let folder = tempfile::tempdir().expect("a folder");
    assert_eq!(
        SyncRules::read(folder.path()).expect("rules"),
        SyncRules::default()
    );
    fs::create_dir_all(folder.path().join(".beresta")).expect("made");
    fs::write(
        folder.path().join(".beresta/sync.toml"),
        "[leave]\nnames = [\"x\"]\n",
    )
    .expect("written");
    assert_eq!(
        SyncRules::read(folder.path()).expect("rules").leave.names,
        ["x"]
    );
}

#[test]
fn a_file_over_the_limit_waits_until_the_writer_keeps_it() {
    let unset = SyncRules::default();
    let limit = crate::limits::LARGE_MEGABYTES * crate::limits::MEGABYTE;
    assert_eq!(unset.held("+code/run.mp4", limit), None, "at the limit");
    assert_eq!(
        says(unset.held("+code/run.mp4", 3 * limit)),
        Some("large: 150 MB, over the 50 MB a file may be to sync unasked".to_owned())
    );

    let set = rules("[large]\nmegabytes = 1\n\n[keep]\npaths = [\"+code/kept.mp4\"]\n");
    assert_eq!(set.large, crate::limits::MEGABYTE);
    assert!(
        set.held("+code/run.mp4", 2 * crate::limits::MEGABYTE)
            .is_some()
    );
    assert_eq!(
        set.held("+code/kept.mp4", 2 * crate::limits::MEGABYTE),
        None,
        "kept"
    );
    assert!(
        SyncRules::parse("[large]\nsize = 3\n").is_err(),
        "an unknown key"
    );
}
