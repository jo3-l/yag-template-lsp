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

#[test]
fn skip_comments_respect_formatter_contract() {
    let comment = "{{/* fmt: skip */}}";
    assert_placements_of_comment_respect_contract(comment, ["{{if .A}}", "{{$x:=1}}", "{{end}}"]);
    assert_placements_of_comment_respect_contract(comment, ["{{if .A}}", "text {{print\n1}}", "{{end}}"]);
}

#[test]
fn off_comments_respect_formatter_contract() {
    let comment = "{{/* fmt: off */}}";
    assert_placements_of_comment_respect_contract(comment, ["{{if .A}}", "{{$x:=1}}", "{{end}}"]);
    assert_placements_of_comment_respect_contract(comment, ["{{if .A}}", "text {{print\n1}}", "{{end}}"]);
}

#[test]
fn on_comments_respect_formatter_contract() {
    let comment = "{{/* fmt: on */}}";
    let block = "{{if .A}} \n  {{$x:=1}} {{end}}";
    assert_placements_of_comment_respect_contract(comment, ["{{/* fmt: off */}}", block, "{{$y:=1}}"]);
    assert_placements_of_comment_respect_contract(
        comment,
        ["{{if .A}}{{/* fmt: off */}}", "{{$x:=1}}", "{{$y:=1}}{{end}}"],
    );
}

fn assert_placements_respect_contract(parts: [&str; 3]) {
    assert_placements_of_comment_respect_contract("{{/* comment */}}", parts);
}

/// Check every combination of whitespace and `comment` after each of `parts`.
/// The corpus has too few comments in unusual places to cover them.
fn assert_placements_of_comment_respect_contract(comment: &str, [first, second, third]: [&str; 3]) {
    let gaps = gaps_with_optional_comment(comment);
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

/// Whitespace that may surround `comment`.
fn gaps_with_optional_comment(comment: &str) -> Vec<String> {
    let whitespace = ["", " ", "\n"];
    let mut gaps = whitespace.map(str::to_owned).to_vec();
    for before in whitespace {
        for after in whitespace {
            gaps.push(format!("{before}{comment}{after}"));
        }
    }
    gaps
}
