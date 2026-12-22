mod support;

use std::fs;
use std::path::Path;

use support::{assert_no_failures, files_with_extension, format_checking_contract};
use yag_template_format::FormatOptions;
use yag_template_format::config::parse_options;

const FIXTURE_ROOT: &str = "tests/snapshots";
const UPDATE_ENV: &str = "YAG_UPDATE_SNAPSHOTS";

#[test]
fn fixtures_match_their_snapshots() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURE_ROOT);
    let fixtures = files_with_extension(&root, "in");
    assert!(!fixtures.is_empty(), "no fixtures found in {}", root.display());
    let update = std::env::var_os(UPDATE_ENV).is_some_and(|value| value == "1");

    let mut failures = Vec::new();
    for path in fixtures {
        if let Err(problem) = check_fixture(&path, update) {
            failures.push(format!("{}: {problem}", path.display()));
        }
    }
    for snapshot in files_with_extension(&root, "out") {
        if !snapshot.with_extension("in").is_file() {
            failures.push(format!("{}: snapshot has no fixture", snapshot.display()));
        }
    }
    assert_no_failures(&failures);
}

/// Compare a fixture's output with its snapshot, or write the snapshot if
/// `update` is set. Output that breaks the formatter contract is never written.
fn check_fixture(path: &Path, update: bool) -> Result<(), String> {
    let (options, source) = read_fixture(path);
    let actual = format_checking_contract(&source, &options)?;

    let snapshot_path = path.with_extension("out");
    if update {
        fs::write(&snapshot_path, actual).unwrap();
        return Ok(());
    }
    let expected = fs::read_to_string(&snapshot_path)
        .map_err(|error| format!("could not read its snapshot: {error}\nset {UPDATE_ENV}=1 to create it"))?;
    if actual != expected {
        return Err(format!(
            "output differs from its snapshot\nexpected:\n{expected}\nactual:\n{actual}\nset {UPDATE_ENV}=1 to accept it"
        ));
    }
    Ok(())
}

/// Split a fixture into the options set by its front matter, if any, and its
/// template source.
fn read_fixture(path: &Path) -> (FormatOptions, String) {
    let contents = fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let Some(rest) = contents.strip_prefix("---\n") else {
        return (FormatOptions::default(), contents);
    };
    let (front_matter, source) = rest
        .split_once("\n---\n")
        .unwrap_or_else(|| panic!("{}: front matter has no closing ---", path.display()));
    let options = parse_options(path, front_matter).unwrap_or_else(|error| panic!("{error}"));
    (options, source.to_owned())
}
