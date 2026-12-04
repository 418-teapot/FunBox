//! Rounding modes of the ISA.

/// Rounding mode applied by an instruction.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RoundingMode {
    /// The instruction does not round.
    None,
    /// Round to nearest, ties to even.
    Rne,
    /// Round towards zero.
    Rtz,
    /// Round down, towards negative infinity.
    Rdn,
    /// Round up, towards positive infinity.
    Rup,
    /// Round to nearest, ties away from zero.
    Rmm,
}

impl RoundingMode {
    /// Every rounding mode of the ISA, in the order of their codes.
    pub const ALL: &[Self] = &[
        Self::None,
        Self::Rne,
        Self::Rtz,
        Self::Rdn,
        Self::Rup,
        Self::Rmm,
    ];

    /// The code the rounding field of a word carries for this mode.
    #[must_use]
    pub const fn code(self) -> u64 {
        match self {
            Self::None => 0,
            Self::Rne => 1,
            Self::Rtz => 2,
            Self::Rdn => 3,
            Self::Rup => 4,
            Self::Rmm => 5,
        }
    }

    /// Returns the mode the rounding field carries under `code`, if the ISA
    /// defines one.
    #[must_use]
    pub const fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::None,
            1 => Self::Rne,
            2 => Self::Rtz,
            3 => Self::Rdn,
            4 => Self::Rup,
            5 => Self::Rmm,
            _ => return None,
        })
    }

    /// The name of the mode in assembly text.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Rne => "rne",
            Self::Rtz => "rtz",
            Self::Rdn => "rdn",
            Self::Rup => "rup",
            Self::Rmm => "rmm",
        }
    }

    /// Returns the mode called `name`, if the ISA has one.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|mode| mode.name() == name)
    }
}
