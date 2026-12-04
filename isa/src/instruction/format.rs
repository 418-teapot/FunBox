//! Field layouts of the instruction formats.

/// What the bits of a field carry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FieldKind {
    /// The bits that identify the instruction.
    Opcode,
    /// An operand type, coded by [`Type::code`](crate::Type::code).
    Type,
    /// A rounding mode, coded by [`RoundingMode::code`](crate::RoundingMode::code).
    Rounding,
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
                | FieldKind::Bool
                | FieldKind::Gpr
                | FieldKind::Predicate
                | FieldKind::Immediate
        )
    }
}

/// The layout and the assembly template of one instruction format.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FormatSpec {
    /// The assembly template of the format, which the tools fill in.
    ///
    /// `{name}` stands for the mnemonic of the instruction, and each other
    /// placeholder for a field that carries an operand. A blank separates the
    /// mnemonic from the operands, which commas separate, and a run of blanks
    /// counts as one space.
    pub assembly: &'static str,
    /// The fields of the format, by decreasing significance.
    pub fields: &'static [FieldSpec],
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
