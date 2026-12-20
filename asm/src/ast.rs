//! Abstract syntax tree for `FunBox` assembly programs.

use crate::span::{Span, Spanned};

/// A parsed assembly program.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Program {
    /// Top-level labels and instructions in source order.
    pub items: Vec<Item>,
}

/// One top-level item in an assembly program.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Item {
    /// A standalone label definition (`^name:`).
    Label(LabelDef),
    /// An instruction statement.
    Inst(Box<InstAst>),
}

/// A standalone label definition (`^name:`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LabelDef {
    /// Label name without the leading `^` or trailing `:`.
    pub name: Spanned<String>,
    /// Full span of the label definition (`^name:`).
    pub span: Span,
}

/// A leading predicate guard (`@p0` or `@!p0`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GuardAst {
    /// Whether the predicate is negated with `!`.
    pub inverted: bool,
    /// Predicate register name (e.g. `"p0"`, `"pt"`).
    pub pred: Spanned<String>,
    /// Full span from `@` through the predicate name.
    pub span: Span,
}

/// A parsed instruction statement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InstAst {
    /// Optional leading predicate guard (`@p0`, `@!p0`).
    pub guard: Option<GuardAst>,
    /// Left-hand side destination operands before `=`.
    pub lhs: Vec<OperandAst>,
    /// Instruction mnemonic.
    pub mnemonic: Spanned<String>,
    /// Dot-modifiers attached to the mnemonic (without leading `.`).
    pub modifiers: Vec<Spanned<String>>,
    /// Positional operands following the mnemonic.
    pub operands: Vec<OperandAst>,
    /// Optional trailing `: <type>` annotation.
    pub ty: Option<TypeExpr>,
    /// Full span of the instruction on its line.
    pub span: Span,
}

/// A memory address operand (`space[base (+|-) offset]`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AddressAst {
    /// Address space name (e.g. `"global"`).
    pub space: Spanned<String>,
    /// Base register name (e.g. `"r1"`).
    pub base: Spanned<String>,
    /// Optional signed offset text (`"+4"`, `"-0x10"`).
    pub offset: Option<Spanned<String>>,
    /// Full span from `space` through `]`.
    pub span: Span,
}

/// An operand in an instruction's left-hand side or operand list.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum OperandAst {
    /// A register, immediate, or scalar identifier token.
    Atom(Spanned<String>),
    /// A memory address expression `space[base (+|-) offset]`.
    Addr(AddressAst),
    /// A branch target label reference `^name`.
    Label(Spanned<String>),
}

impl OperandAst {
    /// Source span of this operand.
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::Atom(spanned) | Self::Label(spanned) => spanned.span,
            Self::Addr(addr) => addr.span,
        }
    }
}

/// A type annotation expression after `:`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TypeExpr {
    /// A named scalar type (e.g. `u64`, `f32`, `bool`).
    Named(Spanned<String>),
    /// A vector type (reserved for future SIMD extensions).
    Vector {
        /// Element type.
        elem: Box<Self>,
        /// Number of lanes.
        lanes: u32,
        /// Source span of the vector type expression.
        span: Span,
    },
    /// A function signature type (reserved for future call/function syntax).
    Fn {
        /// Parameter types.
        params: Vec<Self>,
        /// Return types.
        results: Vec<Self>,
        /// Source span of the function type expression.
        span: Span,
    },
}

impl TypeExpr {
    /// Source span of this type expression.
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::Named(spanned) => spanned.span,
            Self::Vector { span, .. } | Self::Fn { span, .. } => *span,
        }
    }
}
