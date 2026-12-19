//! Comparison condition codes of the ISA.

use std::cmp::Ordering;

/// Comparison condition encoded as a 4-bit `[U, L, G, E]` mask.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Condition {
    /// Never true (`0b0000`).
    False,
    /// Ordered equal (`0b0001`).
    Oeq,
    /// Ordered greater than (`0b0010`).
    Ogt,
    /// Ordered greater than or equal (`0b0011`).
    Oge,
    /// Ordered less than (`0b0100`).
    Olt,
    /// Ordered less than or equal (`0b0101`).
    Ole,
    /// Ordered not equal (`0b0110`).
    One,
    /// Ordered: neither operand is NaN (`0b0111`).
    Ord,
    /// Unordered: at least one operand is NaN (`0b1000`).
    Uno,
    /// Unordered or equal (`0b1001`).
    Ueq,
    /// Unordered or greater than (`0b1010`).
    Ugt,
    /// Unordered or greater than or equal (`0b1011`).
    Uge,
    /// Unordered or less than (`0b1100`).
    Ult,
    /// Unordered or less than or equal (`0b1101`).
    Ule,
    /// Unordered or not equal (`0b1110`).
    Une,
    /// Always true (`0b1111`).
    True,
}

impl Condition {
    /// Bit mask for the equal relation (`bit 0`).
    pub const EQ_BIT: u64 = 1 << 0;
    /// Bit mask for the greater-than relation (`bit 1`).
    pub const GT_BIT: u64 = 1 << 1;
    /// Bit mask for the less-than relation (`bit 2`).
    pub const LT_BIT: u64 = 1 << 2;
    /// Bit mask for the unordered (NaN) relation (`bit 3`).
    pub const UNO_BIT: u64 = 1 << 3;

    /// Every condition code of the ISA, in the order of their 4-bit encodings.
    pub const ALL: &[Self] = &[
        Self::False,
        Self::Oeq,
        Self::Ogt,
        Self::Oge,
        Self::Olt,
        Self::Ole,
        Self::One,
        Self::Ord,
        Self::Uno,
        Self::Ueq,
        Self::Ugt,
        Self::Uge,
        Self::Ult,
        Self::Ule,
        Self::Une,
        Self::True,
    ];

    /// The 4-bit `[U, L, G, E]` encoding carried in the `cond` field.
    #[must_use]
    pub const fn code(self) -> u64 {
        match self {
            Self::False => 0,
            Self::Oeq => Self::EQ_BIT,
            Self::Ogt => Self::GT_BIT,
            Self::Oge => Self::GT_BIT | Self::EQ_BIT,
            Self::Olt => Self::LT_BIT,
            Self::Ole => Self::LT_BIT | Self::EQ_BIT,
            Self::One => Self::LT_BIT | Self::GT_BIT,
            Self::Ord => Self::LT_BIT | Self::GT_BIT | Self::EQ_BIT,
            Self::Uno => Self::UNO_BIT,
            Self::Ueq => Self::UNO_BIT | Self::EQ_BIT,
            Self::Ugt => Self::UNO_BIT | Self::GT_BIT,
            Self::Uge => Self::UNO_BIT | Self::GT_BIT | Self::EQ_BIT,
            Self::Ult => Self::UNO_BIT | Self::LT_BIT,
            Self::Ule => Self::UNO_BIT | Self::LT_BIT | Self::EQ_BIT,
            Self::Une => Self::UNO_BIT | Self::LT_BIT | Self::GT_BIT,
            Self::True => {
                Self::UNO_BIT | Self::LT_BIT | Self::GT_BIT | Self::EQ_BIT
            }
        }
    }

    /// Returns the condition encoded by `code`, if `code` is in `0..=15`.
    #[must_use]
    pub const fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::False,
            1 => Self::Oeq,
            2 => Self::Ogt,
            3 => Self::Oge,
            4 => Self::Olt,
            5 => Self::Ole,
            6 => Self::One,
            7 => Self::Ord,
            8 => Self::Uno,
            9 => Self::Ueq,
            10 => Self::Ugt,
            11 => Self::Uge,
            12 => Self::Ult,
            13 => Self::Ule,
            14 => Self::Une,
            15 => Self::True,
            _ => return None,
        })
    }

    /// The canonical floating-point assembly suffix of this condition.
    #[must_use]
    pub const fn float_name(self) -> &'static str {
        match self {
            Self::False => "false",
            Self::Oeq => "oeq",
            Self::Ogt => "ogt",
            Self::Oge => "oge",
            Self::Olt => "olt",
            Self::Ole => "ole",
            Self::One => "one",
            Self::Ord => "ord",
            Self::Uno => "uno",
            Self::Ueq => "ueq",
            Self::Ugt => "ugt",
            Self::Uge => "uge",
            Self::Ult => "ult",
            Self::Ule => "ule",
            Self::Une => "une",
            Self::True => "true",
        }
    }

    /// The canonical integer assembly suffix of this condition, if integer
    /// comparisons support it.
    #[must_use]
    pub const fn int_name(self) -> Option<&'static str> {
        Some(match self {
            Self::Oeq => "eq",
            Self::Ogt => "gt",
            Self::Oge => "ge",
            Self::Olt => "lt",
            Self::Ole => "le",
            Self::One => "ne",
            _ => return None,
        })
    }

    /// Whether integer comparisons support this condition (`eq`, `gt`, `ge`,
    /// `lt`, `le`, `ne`).
    #[must_use]
    pub const fn is_int_supported(self) -> bool {
        self.int_name().is_some()
    }

    /// Returns the condition with floating-point assembly suffix `name`, if any.
    #[must_use]
    pub fn from_float_name(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|cond| cond.float_name() == name)
    }

    /// Returns the condition with integer assembly suffix `name`, if any.
    #[must_use]
    pub fn from_int_name(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|cond| cond.int_name() == Some(name))
    }

    /// Evaluates this condition against an ordering (`None` for unordered/NaN).
    #[must_use]
    pub const fn matches(self, ordering: Option<Ordering>) -> bool {
        let bit = match ordering {
            Some(Ordering::Equal) => Self::EQ_BIT,
            Some(Ordering::Greater) => Self::GT_BIT,
            Some(Ordering::Less) => Self::LT_BIT,
            None => Self::UNO_BIT,
        };
        self.code() & bit != 0
    }
}
