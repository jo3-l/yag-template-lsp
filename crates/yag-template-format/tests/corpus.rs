mod support;

use std::fs;
use std::path::Path;

use support::{assert_no_failures, files_with_extension, format_checking_contract};
use yag_template_format::FormatOptions;

const CORPUS_ROOT: &str = "tests/corpus/yagpdb-cc/src";

const NARROW_WIDTH: usize = 40;

#[test]
fn corpus_respects_formatter_contract() {
    assert_corpus_respects_contract(FormatOptions::default().max_width, str::to_owned);
}

#[test]
fn corpus_respects_formatter_contract_at_a_narrow_width() {
    assert_corpus_respects_contract(NARROW_WIDTH, str::to_owned);
}

#[test]
fn packed_corpus_respects_formatter_contract() {
    assert_corpus_respects_contract(FormatOptions::default().max_width, pack_actions);
}

#[test]
fn packed_corpus_respects_formatter_contract_at_a_narrow_width() {
    assert_corpus_respects_contract(NARROW_WIDTH, pack_actions);
}

fn assert_corpus_respects_contract(max_width: usize, prepare_source: fn(&str) -> String) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(CORPUS_ROOT);
    let templates = files_with_extension(&root, "tmpl");
    assert!(!templates.is_empty(), "no templates found in {}", root.display());
    let options = FormatOptions {
        max_width,
        ..FormatOptions::default()
    };

    let mut failures = Vec::new();
    for path in templates {
        let source = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        if let Err(problem) = format_checking_contract(&prepare_source(&source), &options) {
            failures.push(format!("{}: {problem}", path.display()));
        }
    }
    assert_no_failures(&failures);
}

/// Join each line ending in an action with the line after it, so that actions
/// and text share long lines.
fn pack_actions(source: &str) -> String {
    let mut packed = String::new();
    for line in source.lines() {
        if packed.ends_with("}}") {
            packed.push_str(line.trim());
        } else {
            packed.push('\n');
            packed.push_str(line.trim_end());
        }
    }
    packed
}
