//! Field layouts of the instruction formats.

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
    /// The name the assembly template and the builders use.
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

/// The layout and the assembly template of one instruction format.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FormatSpec {
    /// Short identifier of the format (e.g. `"RR"`, `"Load"`).
    pub name: &'static str,
    /// The assembly template of the format, which the tools fill in.
    ///
    /// `{name}` stands for the mnemonic of the instruction, each other
    /// placeholder for a field or an [`ElementSpec`] of
    /// [`elements`](Self::elements). Templates may carry an optional leading
    /// `@{pred} ` prefix, an optional `{lhs} = ` assignment before `{name}`,
    /// modifiers attached to `{name}`, comma-separated operands, and an
    /// optional ` : {type}` suffix. A run of blanks counts as one space.
    pub assembly: &'static str,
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

/// One syntactic element of an assembly template backed by multiple fields.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ElementSpec {
    /// The name the assembly template uses for the element.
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
