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
    /// The conditional line break before an action's `}}`. In a broken group,
    /// `}}` normally gets its own row:
    ///
    /// ```text
    /// {{ print
    ///     "first"
    /// }}
    /// ```
    ///
    /// If the current row already starts with `)`, the break renders as `flat`
    /// instead, so `}}` joins that row:
    ///
    /// ```text
    /// {{ $x := (print
    ///     "first"
    /// ) }}
    /// ```
    ClosingLine { flat: &'static str },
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
    /// Render `head` as a group followed by `tail`, indenting `tail` only when
    /// `head` breaks.
    Hang {
        head: Box<Doc>,
        indent: Indent,
        tail: Box<Doc>,
    },
    /// Add configured indentation to the indentation applied after line breaks in the enclosed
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

/// Join document fragments with `separator`, returning an empty document for
/// an empty iterator.
pub(super) fn join(separator: Doc, parts: impl IntoIterator<Item = Doc>) -> Doc {
    let mut parts = parts.into_iter();
    let Some(first) = parts.next() else {
        return empty();
    };
    concat(std::iter::once(first).chain(parts.flat_map(|part| [separator.clone(), part])))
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

/// A line break before a closing delimiter that becomes `flat` when its group
/// fits or the current row already starts with a closing parenthesis.
pub(super) fn closing_line(flat: &'static str) -> Doc {
    Doc::ClosingLine { flat }
}

/// Attempt to render `doc` on one line before breaking it.
pub(super) fn group(doc: Doc) -> Doc {
    Doc::Group(Box::new(doc))
}

/// Render `head` as a group followed by `tail`, applying `indent` to `tail`
/// only when `head` breaks.
pub(super) fn hang(head: Doc, indent: Indent, tail: Doc) -> Doc {
    Doc::Hang {
        head: Box::new(head),
        indent,
        tail: Box::new(tail),
    }
}

/// Apply `indent` after line breaks inside `doc`.
pub(super) fn indent(indent: Indent, doc: Doc) -> Doc {
    Doc::Indent(indent, Box::new(doc))
}
