//! Document rules for template action delimiters.

use yag_template_syntax::ast::{LeftDelim, RightDelim};

use crate::DelimiterPadding;
use crate::lower::Formatter;
use crate::pretty::{Doc, closing_line, concat, group, text};

impl Formatter<'_> {
    pub(super) fn delimited(&self, (left_delim, right_delim): (LeftDelim, RightDelim), body: Doc) -> Doc {
        // Trim delimiters require one space, while ordinary delimiters follow
        // the configured padding.
        let ordinary_padding = match self.options.delimiter_padding {
            DelimiterPadding::None => "",
            DelimiterPadding::Spaces => " ",
        };
        let (left, left_padding) = if left_delim.has_trim_marker() {
            ("{{-", " ")
        } else {
            ("{{", ordinary_padding)
        };
        let (right, right_padding) = if right_delim.has_trim_marker() {
            ("-}}", " ")
        } else {
            ("}}", ordinary_padding)
        };
        group(concat([
            text(left),
            text(left_padding),
            body,
            closing_line(right_padding),
            text(right),
        ]))
    }
}
