//! Field layouts and structured syntax of the instruction formats.

use std::fmt::Write as _;

/// What the bits of a field carry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FieldKind {
    /// The bits that identify the instruction.
    Opcode,
    /// An operand type.
    Type,
    /// A rounding mode.
    Rounding,
    /// A comparison condition code.
    Condition,
    /// A one-bit flag.
    Bool,
    /// Bits that carry neither identity nor an operand.
    Reserved,
    /// The index of a general-purpose register.
    Gpr,
    /// The index of a predicate.
    Predicate,
    /// An immediate value.
    Immediate,
    /// An address space.
    Space,
    /// An access width.
    Width,
    /// A cache policy.
    Cache,
    /// A widening extension.
    Extension,
    /// A signed byte offset.
    Offset,
}

/// One field of an instruction format.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FieldSpec {
    /// The name the structured syntax and builders use.
    pub name: &'static str,
    /// Most significant bit of the field.
    pub msb: u32,
    /// Least significant bit of the field.
    pub lsb: u32,
    /// What the bits of the field carry.
    pub kind: FieldKind,
}

impl FieldSpec {
    /// Number of bits the field spans.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.msb - self.lsb + 1
    }

    /// The bits of a word the field occupies.
    #[must_use]
    pub const fn mask(&self) -> u64 {
        width_mask(self.width()) << self.lsb
    }

    /// The value the field holds in `word`.
    #[must_use]
    pub const fn read(&self, word: u64) -> u64 {
        (word >> self.lsb) & width_mask(self.width())
    }

    /// Whether the field stores an operand, and so needs a value from the
    /// instruction.
    #[must_use]
    pub const fn needs_value(&self) -> bool {
        matches!(
            self.kind,
            FieldKind::Type
                | FieldKind::Rounding
                | FieldKind::Condition
                | FieldKind::Bool
                | FieldKind::Gpr
                | FieldKind::Predicate
                | FieldKind::Immediate
                | FieldKind::Space
                | FieldKind::Width
                | FieldKind::Cache
                | FieldKind::Extension
                | FieldKind::Offset
        )
    }
}

/// One positional or suffix slot in an instruction's assembly syntax.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SlotSpec {
    /// A single field named in [`FormatSpec::fields`].
    Field(&'static str),
    /// A composite syntax element named in [`FormatSpec::elements`].
    Element(&'static str),
}

impl SlotSpec {
    /// The field or element name referenced by this slot.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Field(name) | Self::Element(name) => name,
        }
    }
}

/// Leading predicate guard syntax (`@[!]{pred}`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GuardSpec {
    /// Field name of the guard predicate register.
    pub pred: &'static str,
    /// Optional field name of the guard inversion flag.
    pub inverted: Option<&'static str>,
}

/// One dot-modifier accepted after an instruction mnemonic.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ModifierSpec {
    /// Field name in [`FormatSpec::fields`] controlled by this modifier.
    pub field: &'static str,
    /// Whether assembly text must explicitly supply this modifier.
    pub required: bool,
}

/// Structured assembly syntax of an instruction format.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SyntaxSpec {
    /// Optional leading `@[!]{pred}` predicate guard.
    pub guard: Option<GuardSpec>,
    /// Destination slots written before `=`.
    pub lhs: &'static [SlotSpec],
    /// Dot-modifiers attached to the mnemonic, in canonical print order.
    pub modifiers: &'static [ModifierSpec],
    /// Positional operand slots following the mnemonic.
    pub operands: &'static [SlotSpec],
    /// Optional trailing `: {suffix}` annotation slot.
    pub suffix: Option<SlotSpec>,
}

impl SyntaxSpec {
    /// Renders a syntax signature for `mnemonic`.
    #[must_use]
    pub fn render_signature(&self, mnemonic: &str) -> String {
        let mut out = String::new();
        if let Some(guard) = self.guard {
            if guard.inverted.is_some() {
                let _ = write!(out, "[@[!]{{{}}}] ", guard.pred);
            } else {
                let _ = write!(out, "[@{{{}}}] ", guard.pred);
            }
        }
        if !self.lhs.is_empty() {
            for (idx, slot) in self.lhs.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                let _ = write!(out, "{{{}}}", slot.name());
            }
            out.push_str(" = ");
        }
        out.push_str(mnemonic);
        for modifier in self.modifiers {
            if modifier.required {
                let _ = write!(out, ".{{{}}}", modifier.field);
            } else {
                let _ = write!(out, "[.{{{}}}]", modifier.field);
            }
        }
        if !self.operands.is_empty() {
            out.push(' ');
            for (idx, slot) in self.operands.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                let _ = write!(out, "{{{}}}", slot.name());
            }
        }
        if let Some(suffix) = self.suffix {
            let _ = write!(out, " : {{{}}}", suffix.name());
        }
        out
    }
}

/// The layout and structured assembly syntax of one instruction format.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FormatSpec {
    /// Short identifier of the format (e.g. `"RR"`, `"Load"`).
    pub name: &'static str,
    /// Structured assembly syntax of the format.
    pub syntax: SyntaxSpec,
    /// The fields of the format, by decreasing significance.
    pub fields: &'static [FieldSpec],
    /// The elements of the format.
    pub elements: &'static [ElementSpec],
}

/// How an [`ElementSpec`] states the fields it fills in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ElementKind {
    /// The type of a memory access.
    AccessType {
        /// The field that carries the access width.
        width: &'static str,
        /// The field that carries the widening extension, if any.
        extension: Option<&'static str>,
    },
    /// A memory address.
    Address {
        /// The field that carries the address space.
        space: &'static str,
        /// The field that carries the base register.
        base: &'static str,
        /// The field that carries the signed byte offset.
        offset: &'static str,
    },
}

impl ElementKind {
    /// The fields this element fills in, paired with the [`FieldKind`] of each.
    #[must_use]
    pub fn fields(self) -> Vec<(&'static str, FieldKind)> {
        match self {
            Self::AccessType {
                width,
                extension: Some(extension),
            } => vec![
                (width, FieldKind::Width),
                (extension, FieldKind::Extension),
            ],
            Self::AccessType {
                width,
                extension: None,
            } => vec![(width, FieldKind::Width)],
            Self::Address {
                space,
                base,
                offset,
            } => {
                vec![
                    (space, FieldKind::Space),
                    (base, FieldKind::Gpr),
                    (offset, FieldKind::Offset),
                ]
            }
        }
    }
}

/// One composite syntactic element backed by multiple fields.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ElementSpec {
    /// The name the structured syntax uses for the element.
    pub label: &'static str,
    /// How the text of the element states its fields.
    pub kind: ElementKind,
}

/// Mask of the low `width` bits of a word.
pub const fn width_mask(width: u32) -> u64 {
    if width >= u64::BITS {
        u64::MAX
    } else {
        (1_u64 << width) - 1
    }
}

/// Whether `value` fits in `width` bits.
pub const fn fits(value: u64, width: u32) -> bool {
    width >= u64::BITS || value >> width == 0
}
