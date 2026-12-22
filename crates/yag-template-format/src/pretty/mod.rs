//! Document algebra and construction helpers for pretty-printing.

use crate::Indent;

mod render;

pub(super) use render::render;

#[derive(Debug, Clone, Eq, PartialEq)]
pub(super) enum Doc {
    /// A run of output whose surrounding whitespace and line breaks belong to
    /// the enclosing document.
    Text(String),
    /// Render each child in order.
    Concat(Vec<Doc>),
    /// An unconditional newline. Unlike `SoftLine`, it never flattens to a
    /// space when enclosed by a `Group`.
    Line,
    /// A conditional line break: `flat` in a flat `Group`, or a newline in a
    /// broken group.
    SoftLine { flat: &'static str },
    /// The space before an action's `}}`, left out where `}}` starts a row.
    ClosingPadding(&'static str),
    /// Keep every group around this document from rendering flat.
    ForceBreak,
    /// Attempt to render the enclosed document on the current line. The
    /// renderer selects flat or broken mode using its bounded `fits` probe.
    ///
    /// For example, `Group(Text("hello") + SoftLine + Text("world"))`
    /// becomes:
    ///
    /// ```text
    /// hello world
    /// ```
    ///
    /// when it fits, or two lines:
    ///
    /// ```text
    /// hello
    /// world
    /// ```
    ///
    /// when it does not.
    Group(Box<Doc>),
    /// Call arguments that wrap like words in a paragraph when the group
    /// around them breaks.
    Fill(Fill),
    /// Add configured indentation to the rows that start with text from the enclosed
    /// document. It has no effect while the document remains flat. For
    /// example, indenting `SoftLine + Text("world")` by two under `hello`
    /// produces:
    ///
    /// ```text
    /// hello world
    /// ```
    ///
    /// when flat, and
    ///
    /// ```text
    /// hello
    ///   world
    /// ```
    ///
    /// when broken.
    Indent(Indent, Box<Doc>),
}

/// See [`Doc::Fill`]. Each item is an argument, preceded by a space or a line
/// break:
///
/// ```text
/// print "first" "second" "third"
///     "fourth" "fifth"
/// ```
///
/// If an item is too long for a row of its own, the items after the prefix each
/// get a row instead:
///
/// ```text
/// joinStr ", "
///     "first"
///     (print "a long argument"
///         "that needs two rows")
/// ```
#[derive(Debug, Clone, Eq, PartialEq)]
pub(super) struct Fill {
    pub(super) items: Vec<Doc>,
    /// How many items stay beside the callee when the others get a row each.
    pub(super) prefix_len: usize,
    pub(super) indent: Indent,
    pub(super) last_item: LastItem,
}

/// How a [`Fill`] places its last item.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(super) enum LastItem {
    /// Like any other item.
    Ordinary,
    /// Open on the current row, even if the item must then break.
    Hugged,
    /// Like `Hugged`, unless the item fits on a row of its own.
    HuggedIfTooLong,
}

impl Doc {
    /// Wrap the document in a group (allowing it to render on a single line, if it fits)
    /// when `allow_compact` is true.
    pub(super) fn group_if(self, yes: bool) -> Self {
        if yes { Self::Group(Box::new(self)) } else { self }
    }
}

/// A normal layout-owned atom.
pub(super) fn text(text: impl Into<String>) -> Doc {
    Doc::Text(text.into())
}

/// Concatenate document fragments in order.
pub(super) fn concat(parts: impl IntoIterator<Item = Doc>) -> Doc {
    Doc::Concat(parts.into_iter().collect())
}

/// Concatenate only successful document fragments, propagating failure to the
/// enclosing typed rule when any fragment cannot be constructed.
pub(super) fn try_concat(parts: impl IntoIterator<Item = Option<Doc>>) -> Option<Doc> {
    parts.into_iter().collect::<Option<Vec<_>>>().map(concat)
}

/// An empty document fragment.
pub(super) fn empty() -> Doc {
    concat([])
}

/// A fixed horizontal space.
pub(super) fn space() -> Doc {
    text(" ")
}

/// An unconditional line break.
pub(super) fn hard_line() -> Doc {
    Doc::Line
}

/// A line break that becomes a space when its group fits.
pub(super) fn soft_line() -> Doc {
    Doc::SoftLine { flat: " " }
}

/// A line break that disappears when its group fits.
pub(super) fn soft_break() -> Doc {
    Doc::SoftLine { flat: "" }
}

/// The space before a closing delimiter, left out where the delimiter starts a
/// row.
pub(super) fn closing_padding(padding: &'static str) -> Doc {
    Doc::ClosingPadding(padding)
}

/// Keep every group around this document from rendering flat.
pub(super) fn force_break() -> Doc {
    Doc::ForceBreak
}

/// Attempt to render `doc` on one line before breaking it.
pub(super) fn group(doc: Doc) -> Doc {
    Doc::Group(Box::new(doc))
}

/// Apply `indent` to the rows that start with text from `doc`.
pub(super) fn indent(indent: Indent, doc: Doc) -> Doc {
    Doc::Indent(indent, Box::new(doc))
}
