mod support;

use std::path::{Path, PathBuf};

use support::assert_format_result_preserving_fingerprint;
use yag_template_envdefs::bundled_envdefs;
use yag_template_format::{FormatOptions, format};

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
    let templates = template_files(&root);
    assert!(!templates.is_empty(), "no templates found in {}", root.display());
    let envdefs = bundled_envdefs::load();
    let options = FormatOptions {
        max_width,
        ..FormatOptions::default()
    };

    for path in templates {
        let source = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let source = prepare_source(&source);
        let result = format(&source, envdefs, &options);
        assert_format_result_preserving_fingerprint(&source, &options, &result, path.display());
    }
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

fn template_files(directory: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap_or_else(|error| panic!("{}: {error}", directory.display())) {
        let path = entry
            .unwrap_or_else(|error| panic!("{}: {error}", directory.display()))
            .path();
        if path.is_dir() {
            files.extend(template_files(&path));
        } else if path.extension().is_some_and(|extension| extension == "tmpl") {
            files.push(path);
        }
    }
    files.sort();
    files
}
