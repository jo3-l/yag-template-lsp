mod support;

use support::{assert_no_failures, format_checking_contract};
use yag_template_format::FormatOptions;

const WIDTHS: [usize; 2] = [20, 100];

#[test]
fn comments_around_a_body_respect_formatter_contract() {
    assert_placements_respect_contract(["{{ if .A }}", "{{ $x := 1 }}", "{{ end }}"]);
}

#[test]
fn comments_in_empty_branches_respect_formatter_contract() {
    assert_placements_respect_contract(["{{ if .A }}", "{{ else }}", "{{ end }}"]);
}

/// Check every combination of whitespace and comments after each of `parts`.
/// The corpus has too few comments in unusual places to cover them.
fn assert_placements_respect_contract([first, second, third]: [&str; 3]) {
    let gaps = gaps_with_optional_comment();
    let mut failures = Vec::new();
    for after_first in &gaps {
        for after_second in &gaps {
            for after_third in &gaps {
                let source = format!("{first}{after_first}{second}{after_second}{third}{after_third}");
                for max_width in WIDTHS {
                    let options = FormatOptions {
                        max_width,
                        ..FormatOptions::default()
                    };
                    if let Err(problem) = format_checking_contract(&source, &options) {
                        failures.push(format!("{source:?} at width {max_width}: {problem}"));
                    }
                }
            }
        }
    }
    assert_no_failures(&failures);
}

/// Whitespace that may surround a comment.
fn gaps_with_optional_comment() -> Vec<String> {
    let whitespace = ["", " ", "\n"];
    let mut gaps = whitespace.map(str::to_owned).to_vec();
    for before in whitespace {
        for after in whitespace {
            gaps.push(format!("{before}{{{{/* comment */}}}}{after}"));
        }
    }
    gaps
}
