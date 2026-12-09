//! Operand types of the ISA.

/// Operand type of an instruction.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Type {
    /// 64-bit signed integer.
    S64,
    /// 64-bit unsigned integer.
    U64,
    /// 32-bit signed integer.
    S32,
    /// 32-bit unsigned integer.
    U32,
    /// 16-bit signed integer.
    S16,
    /// 16-bit unsigned integer.
    U16,
    /// 8-bit signed integer.
    S8,
    /// 8-bit unsigned integer.
    U8,
    /// IEEE 754 binary32 floating point.
    F32,
    /// TensorFloat-32: binary32 with a 10-bit significand.
    Tf32,
    /// IEEE 754 binary16 floating point.
    F16,
    /// Brain floating point: binary16 with 8 significand bits.
    Bf16,
    /// FP8 E8M0: an unsigned scale with a NaN and no infinities.
    F8e8m0fnu,
    /// FP8 E5M2 floating point.
    F8e5m2,
    /// FP8 E5M2 with a NaN and no infinities, biased away from zero.
    F8e5m2fnuz,
    /// FP8 E4M3FN: two NaN encodings (0x7f and 0xff), no infinities.
    F8e4m3fn,
    /// FP8 E4M3 with a NaN and no infinities, biased away from zero.
    F8e4m3fnuz,
    /// FP6 E3M2 with no infinities and no NaNs.
    F6e3m2fn,
    /// FP6 E2M3 with no infinities and no NaNs.
    F6e2m3fn,
    /// FP4 E2M1 with no infinities and no NaNs.
    F4e2m1fn,
    /// A one-bit truth value, which carries no arithmetic.
    Bool,
}

impl Type {
    /// Every type of the ISA, in the order of their codes.
    pub const ALL: &[Self] = &[
        Self::U64,
        Self::S64,
        Self::U32,
        Self::S32,
        Self::U16,
        Self::S16,
        Self::U8,
        Self::S8,
        Self::F32,
        Self::Tf32,
        Self::F16,
        Self::Bf16,
        Self::F8e8m0fnu,
        Self::F8e5m2,
        Self::F8e5m2fnuz,
        Self::F8e4m3fn,
        Self::F8e4m3fnuz,
        Self::F6e3m2fn,
        Self::F6e2m3fn,
        Self::F4e2m1fn,
        Self::Bool,
    ];

    /// The code the type field of a word carries for this type.
    #[must_use]
    pub const fn code(self) -> u64 {
        match self {
            Self::U64 => 0,
            Self::S64 => 1,
            Self::U32 => 2,
            Self::S32 => 3,
            Self::U16 => 4,
            Self::S16 => 5,
            Self::U8 => 6,
            Self::S8 => 7,
            Self::F32 => 8,
            Self::Tf32 => 9,
            Self::F16 => 10,
            Self::Bf16 => 11,
            Self::F8e8m0fnu => 12,
            Self::F8e5m2 => 13,
            Self::F8e5m2fnuz => 14,
            Self::F8e4m3fn => 15,
            Self::F8e4m3fnuz => 16,
            Self::F6e3m2fn => 17,
            Self::F6e2m3fn => 18,
            Self::F4e2m1fn => 19,
            Self::Bool => 31,
        }
    }

    /// Returns the type the type field carries under `code`, if the ISA
    /// defines one.
    #[must_use]
    pub const fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::U64,
            1 => Self::S64,
            2 => Self::U32,
            3 => Self::S32,
            4 => Self::U16,
            5 => Self::S16,
            6 => Self::U8,
            7 => Self::S8,
            8 => Self::F32,
            9 => Self::Tf32,
            10 => Self::F16,
            11 => Self::Bf16,
            12 => Self::F8e8m0fnu,
            13 => Self::F8e5m2,
            14 => Self::F8e5m2fnuz,
            15 => Self::F8e4m3fn,
            16 => Self::F8e4m3fnuz,
            17 => Self::F6e3m2fn,
            18 => Self::F6e2m3fn,
            19 => Self::F4e2m1fn,
            31 => Self::Bool,
            _ => return None,
        })
    }

    /// The name of the type in assembly text.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::S64 => "s64",
            Self::U64 => "u64",
            Self::S32 => "s32",
            Self::U32 => "u32",
            Self::S16 => "s16",
            Self::U16 => "u16",
            Self::S8 => "s8",
            Self::U8 => "u8",
            Self::F32 => "f32",
            Self::Tf32 => "tf32",
            Self::F16 => "f16",
            Self::Bf16 => "bf16",
            Self::F8e8m0fnu => "f8e8m0fnu",
            Self::F8e5m2 => "f8e5m2",
            Self::F8e5m2fnuz => "f8e5m2fnuz",
            Self::F8e4m3fn => "f8e4m3fn",
            Self::F8e4m3fnuz => "f8e4m3fnuz",
            Self::F6e3m2fn => "f6e3m2fn",
            Self::F6e2m3fn => "f6e2m3fn",
            Self::F4e2m1fn => "f4e2m1fn",
            Self::Bool => "bool",
        }
    }

    /// Returns the type called `name`, if the ISA has one.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|kind| kind.name() == name)
    }

    /// Whether the type is a floating-point type.
    #[must_use]
    pub const fn is_float(self) -> bool {
        matches!(
            self,
            Self::F32
                | Self::Tf32
                | Self::F16
                | Self::Bf16
                | Self::F8e8m0fnu
                | Self::F8e5m2
                | Self::F8e5m2fnuz
                | Self::F8e4m3fn
                | Self::F8e4m3fnuz
                | Self::F6e3m2fn
                | Self::F6e2m3fn
                | Self::F4e2m1fn
        )
    }

    /// Whether the type is an integer type.
    #[must_use]
    pub const fn is_integer(self) -> bool {
        matches!(
            self,
            Self::S64
                | Self::U64
                | Self::S32
                | Self::U32
                | Self::S16
                | Self::U16
                | Self::S8
                | Self::U8
        )
    }

    /// The width of the type in bits.
    #[must_use]
    pub const fn width(self) -> u32 {
        match self {
            Self::S64 | Self::U64 => 64,
            Self::S32 | Self::U32 | Self::F32 | Self::Tf32 => 32,
            Self::S16 | Self::U16 | Self::F16 | Self::Bf16 => 16,
            Self::S8
            | Self::U8
            | Self::F8e8m0fnu
            | Self::F8e5m2
            | Self::F8e5m2fnuz
            | Self::F8e4m3fn
            | Self::F8e4m3fnuz => 8,
            Self::F6e3m2fn | Self::F6e2m3fn => 6,
            Self::F4e2m1fn => 4,
            Self::Bool => 1,
        }
    }

    /// Whether an integer type is signed, or `None` for a float or a boolean.
    #[must_use]
    pub const fn signedness(self) -> Option<bool> {
        match self {
            Self::S64 | Self::S32 | Self::S16 | Self::S8 => Some(true),
            Self::U64 | Self::U32 | Self::U16 | Self::U8 => Some(false),
            Self::F32
            | Self::Tf32
            | Self::F16
            | Self::Bf16
            | Self::F8e8m0fnu
            | Self::F8e5m2
            | Self::F8e5m2fnuz
            | Self::F8e4m3fn
            | Self::F8e4m3fnuz
            | Self::F6e3m2fn
            | Self::F6e2m3fn
            | Self::F4e2m1fn
            | Self::Bool => None,
        }
    }
}
