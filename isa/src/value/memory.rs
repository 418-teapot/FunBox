//! Memory field values of the ISA.

use crate::Operation;
use crate::instruction::format::width_mask;

/// Address space of a memory instruction.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AddressSpace {
    /// The `generic` space.
    Generic,
    /// The `global` space.
    Global,
    /// The `shared` space.
    Shared,
    /// The `local` space.
    Local,
    /// The `const` space.
    Const,
    /// The `param` space.
    Param,
}

impl AddressSpace {
    /// Every address space of the ISA, in the order of their codes.
    pub const ALL: &[Self] = &[
        Self::Generic,
        Self::Global,
        Self::Shared,
        Self::Local,
        Self::Const,
        Self::Param,
    ];

    /// Number of address spaces defined by the ISA.
    pub const COUNT: usize = Self::ALL.len();

    /// Zero-based index of this space in [`Self::ALL`].
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Generic => 0,
            Self::Global => 1,
            Self::Shared => 2,
            Self::Local => 3,
            Self::Const => 4,
            Self::Param => 5,
        }
    }

    /// The code the space field of a word carries for this space.
    #[must_use]
    pub const fn code(self) -> u64 {
        self.index() as u64
    }

    /// Returns the space the space field carries under `code`, if the ISA
    /// defines one.
    #[must_use]
    pub const fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Generic,
            1 => Self::Global,
            2 => Self::Shared,
            3 => Self::Local,
            4 => Self::Const,
            5 => Self::Param,
            _ => return None,
        })
    }

    /// The name of the space in assembly text.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Generic => "generic",
            Self::Global => "global",
            Self::Local => "local",
            Self::Shared => "shared",
            Self::Const => "const",
            Self::Param => "param",
        }
    }

    /// Returns the space called `name`, if the ISA has one.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|space| space.name() == name)
    }

    /// Whether memory in this space is writable.
    #[must_use]
    pub const fn is_writable(self) -> bool {
        matches!(
            self,
            Self::Generic | Self::Global | Self::Shared | Self::Local
        )
    }

    /// Whether `operation` supports accesses in this address space.
    #[must_use]
    pub const fn supports(self, operation: Operation) -> bool {
        match operation {
            Operation::Load => true,
            Operation::Store => self.is_writable(),
            Operation::Add
            | Operation::Cmp
            | Operation::Br
            | Operation::Exit => false,
        }
    }
}

/// Access width of a memory instruction.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AccessWidth {
    /// 8-bit access.
    W8,
    /// 16-bit access.
    W16,
    /// 32-bit access.
    W32,
    /// 64-bit access.
    W64,
}

impl AccessWidth {
    /// Every access width of the ISA, in the order of their codes.
    pub const ALL: &[Self] = &[Self::W8, Self::W16, Self::W32, Self::W64];

    /// The code the width field of a word carries for this width.
    #[must_use]
    pub const fn code(self) -> u64 {
        match self {
            Self::W8 => 0,
            Self::W16 => 1,
            Self::W32 => 2,
            Self::W64 => 3,
        }
    }

    /// Returns the width the width field carries under `code`, if the ISA
    /// defines one.
    #[must_use]
    pub const fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::W8,
            1 => Self::W16,
            2 => Self::W32,
            3 => Self::W64,
            _ => return None,
        })
    }

    /// The width in bytes.
    #[must_use]
    pub const fn bytes(self) -> usize {
        (self.bits() / 8) as usize
    }

    /// The width in bits.
    #[must_use]
    pub const fn bits(self) -> u32 {
        match self {
            Self::W8 => 8,
            Self::W16 => 16,
            Self::W32 => 32,
            Self::W64 => 64,
        }
    }

    /// Returns the width of `bits` bits, if the ISA defines one.
    #[must_use]
    pub const fn from_bits(bits: u32) -> Option<Self> {
        Some(match bits {
            8 => Self::W8,
            16 => Self::W16,
            32 => Self::W32,
            64 => Self::W64,
            _ => return None,
        })
    }
}

/// Cache policy of a memory instruction.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CachePolicy {
    /// The `ca` policy (cache at all levels).
    Ca,
    /// The `cg` policy (cache at global level).
    Cg,
    /// The `cs` policy (cache streaming).
    Cs,
    /// The `lu` policy (last use).
    Lu,
    /// The `cv` policy (don't cache and fetch again).
    Cv,
    /// The `wb` policy (cache write-back at all coherent levels).
    Wb,
    /// The `wt` policy (cache write-through to global memory).
    Wt,
}

impl CachePolicy {
    /// Every cache policy of the ISA, in the order of their codes.
    pub const ALL: &[Self] = &[
        Self::Ca,
        Self::Cg,
        Self::Cs,
        Self::Lu,
        Self::Cv,
        Self::Wb,
        Self::Wt,
    ];

    /// The code the cache field of a word carries for this policy.
    #[must_use]
    pub const fn code(self) -> u64 {
        match self {
            Self::Ca => 0,
            Self::Cg => 1,
            Self::Cs => 2,
            Self::Lu => 3,
            Self::Cv => 4,
            Self::Wb => 5,
            Self::Wt => 6,
        }
    }

    /// Returns the policy the cache field carries under `code`, if the ISA
    /// defines one.
    #[must_use]
    pub const fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Ca,
            1 => Self::Cg,
            2 => Self::Cs,
            3 => Self::Lu,
            4 => Self::Cv,
            5 => Self::Wb,
            6 => Self::Wt,
            _ => return None,
        })
    }

    /// The name of the policy in assembly text.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ca => "ca",
            Self::Cg => "cg",
            Self::Cs => "cs",
            Self::Lu => "lu",
            Self::Cv => "cv",
            Self::Wb => "wb",
            Self::Wt => "wt",
        }
    }

    /// Returns the policy called `name`, if the ISA has one.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|policy| policy.name() == name)
    }

    /// Whether `operation` supports this cache policy.
    #[must_use]
    pub const fn supports(self, operation: Operation) -> bool {
        match operation {
            Operation::Load => matches!(
                self,
                Self::Ca | Self::Cg | Self::Cs | Self::Lu | Self::Cv
            ),
            Operation::Store => {
                matches!(self, Self::Wb | Self::Cg | Self::Cs | Self::Wt)
            }
            Operation::Add
            | Operation::Cmp
            | Operation::Br
            | Operation::Exit => false,
        }
    }

    /// The default cache policy for `operation`, if any.
    #[must_use]
    pub const fn default_for(operation: Operation) -> Option<Self> {
        match operation {
            Operation::Load => Some(Self::Ca),
            Operation::Store => Some(Self::Wb),
            Operation::Add
            | Operation::Cmp
            | Operation::Br
            | Operation::Exit => None,
        }
    }
}

/// Widening extension of a load.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Extension {
    /// Zero-extend.
    Zero,
    /// Sign-extend.
    Sign,
}

impl Extension {
    /// Every extension of the ISA, in the order of their codes.
    pub const ALL: &[Self] = &[Self::Zero, Self::Sign];

    /// The code the extension field of a word carries for this extension.
    #[must_use]
    pub const fn code(self) -> u64 {
        match self {
            Self::Zero => 0,
            Self::Sign => 1,
        }
    }

    /// Returns the extension the extension field carries under `code`, if the
    /// ISA defines one.
    #[must_use]
    pub const fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Zero,
            1 => Self::Sign,
            _ => return None,
        })
    }
}

/// Inclusive signed `(min, max)` bounds for a `bits`-wide two's-complement
/// offset field, or `None` if `bits` is `0` or greater than `32`.
#[must_use]
pub const fn offset_bounds(bits: u32) -> Option<(i32, i32)> {
    if bits == 0 || bits > i32::BITS {
        return None;
    }

    if bits == i32::BITS {
        return Some((i32::MIN, i32::MAX));
    }

    let half = 1_i32 << (bits - 1);

    Some((-half, half - 1))
}

/// Encodes `offset` as a `bits`-wide two's-complement bit pattern, or `None`
/// if out of range.
#[must_use]
pub fn offset_code(offset: i32, bits: u32) -> Option<u64> {
    let (min, max) = offset_bounds(bits)?;

    if offset < min || offset > max {
        return None;
    }

    let raw = u64::from(u32::from_ne_bytes(offset.to_ne_bytes()));

    Some(raw & width_mask(bits))
}

/// Decodes a `bits`-wide two's-complement bit pattern `code` into a signed
/// offset, or `None` if invalid.
#[must_use]
pub fn offset_from_code(code: u64, bits: u32) -> Option<i32> {
    if bits == 0 || bits > i32::BITS || code > width_mask(bits) {
        return None;
    }

    let raw = u32::try_from(code).ok()?;
    let signed = i32::from_ne_bytes(raw.to_ne_bytes());
    let shift = i32::BITS - bits;

    Some(signed.wrapping_shl(shift) >> shift)
}
