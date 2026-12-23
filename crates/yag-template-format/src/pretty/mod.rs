//! Document algebra and construction helpers for pretty-printing.

use crate::Indent;

mod render;

pub(super) use render::render;

#[derive(Debug, Clone, Eq, PartialEq)]
pub(super) enum Doc {
    /// Text that is output verbatim.
    Text(String),
    /// Render each child in order.
    Concat(Vec<Doc>),
    /// An unconditional newline.
    Line,
    /// A conditional line break: either `flat` in a flat `Group`, or a newline
    /// in a broken group.
    SoftLine { flat: &'static str },
    /// Padding before a closing delimiter, written only if the current row
    /// already contains some text.
    ///
    /// For example, a `ClosingPadding` fragment is used to conditionally add
    /// the space before `}}` in the following cases. (The first gets a space,
    /// and the second doesn't.)
    ///
    /// ```text
    /// {{ $a := (sdict
    ///     "name" "Ada"
    /// ) }}
    ///
    /// {{ $a := sdict
    ///     "name" "Ada"
    /// }}
    /// ```
    ClosingPadding(&'static str),
    /// A marker that forces every enclosing group to break (not just the innermost one).
    /// Outputs nothing on its own.
    ForceBreak,
    /// Attempt to render the enclosed document on the current line. The renderer chooses
    /// either a flat or broken layout for the group depending on the space available.
    ///
    /// For example, `Group(Text("hello") + SoftLine + Text("world"))`
    /// becomes (in flat layout):
    ///
    /// ```text
    /// hello world
    /// ```
    ///
    /// or two lines (in broken layout):
    ///
    /// ```text
    /// hello
    /// world
    /// ```
    Group(Box<Doc>),
    /// Call arguments, rendered in one of three possible styles. See [`Fill`].
    Fill(Fill),
    /// Add specified indentation to the rows that start with text from the enclosed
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

/// The arguments of a call, without the callee. There are three possible layouts:
///
/// - **Flat**, if the enclosing group is flat: all items on one row.
///
/// - **Wrapped**, by default in a broken group: like words in a paragraph, each
///   item goes on the current row if it fits, or else starts a new one.
///
///   ```text
///   print "first" "second" "third"
///       "fourth" "fifth"
///   ```
///
/// - **One item per row**, if wrapping would leave a nested call split over
///   several rows among the other items. The first `prefix_len` items stay
///   beside the callee. Here, `prefix_len` is 1:
///
///   ```text
///   joinStr ", "
///       "first"
///       (print "a long argument"
///           "that needs two rows")
///   ```
///
/// A hugged last item may break without causing the third layout. See
/// [`LastItem`].
#[derive(Debug, Clone, Eq, PartialEq)]
pub(super) struct Fill {
    pub(super) items: Vec<Doc>,
    /// How many leading items belong beside the callee. They always stay there
    /// when each other item gets its own row, and are kept there if possible
    /// when wrapping.
    pub(super) prefix_len: usize,
    pub(super) indent: Indent,
    pub(super) last_item: LastItem,
}

/// How a [`Fill`] places its last item.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(super) enum LastItem {
    /// Like any other item.
    Ordinary,
    /// Start on the current row, even if the item must then break:
    ///
    /// ```text
    /// sendMessage nil (cembed
    ///     "title" "Hello"
    /// )
    /// ```
    Hugged,
    /// If the item does not fit on the current row, move it to a new row if it
    /// fits there unbroken. Otherwise, like `Hugged`. An only item is always
    /// hugged.
    HuggedIfTooLong,
}

impl Doc {
    /// Wrap the document in a group (allowing it to render on a single line, if it fits)
    /// if `yes` is true, otherwise return the document unchanged.
    pub(super) fn group_if(self, yes: bool) -> Self {
        if yes { Self::Group(Box::new(self)) } else { self }
    }
}

/// Output text verbatim.
pub(super) fn text(text: impl Into<String>) -> Doc {
    Doc::Text(text.into())
}

/// Concatenate document fragments in order.
pub(super) fn concat(parts: impl IntoIterator<Item = Doc>) -> Doc {
    Doc::Concat(parts.into_iter().collect())
}

/// Concatenate document fragments in order, returning None when any fragment
/// cannot be constructed.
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

/// Padding before a closing delimiter. See [`Doc::ClosingPadding`].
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
