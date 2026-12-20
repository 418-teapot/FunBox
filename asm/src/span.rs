//! Source spans and spanned AST wrappers.

/// Byte-offset span within a single 1-based source line.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Span {
    /// 1-based source line number.
    pub line: usize,
    /// 0-based inclusive start byte offset within the line.
    pub start: usize,
    /// 0-based exclusive end byte offset within the line.
    pub end: usize,
}

impl Span {
    /// Creates a new span on `line` covering `[start, end)`.
    #[must_use]
    pub const fn new(line: usize, start: usize, end: usize) -> Self {
        Self { line, start, end }
    }

    /// Merges two spans on the same line from `self.start` to `other.end`.
    #[must_use]
    pub const fn to(self, other: Self) -> Self {
        Self {
            line: self.line,
            start: self.start,
            end: other.end,
        }
    }
}

/// A syntax node paired with its source [`Span`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Spanned<T> {
    /// Wrapped value.
    pub value: T,
    /// Source span of the value.
    pub span: Span,
}

impl<T> Spanned<T> {
    /// Wraps `value` with `span`.
    #[must_use]
    pub const fn new(value: T, span: Span) -> Self {
        Self { value, span }
    }
}
