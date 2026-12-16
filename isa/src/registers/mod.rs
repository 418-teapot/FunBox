//! The architectural state of the core: its general-purpose registers, its
//! predicates and its program counter.

#[cfg(test)]
mod test;

/// Number of general-purpose registers in the register file of the core.
pub const GPR_COUNT: usize = 64;

/// The general-purpose register that always reads as zero.
pub const GPR_ZERO: usize = 0;

/// Number of predicate registers of the core.
pub const PREDICATE_COUNT: usize = 8;

/// The predicate that always holds true, which assembly text spells `pt`.
pub const PREDICATE_TRUE: usize = 7;

/// Width of the program counter in bits.
///
/// The program counter is a byte address, so 2 to the power of [`PC_BITS`]
/// bytes of instruction memory are addressable.
pub const PC_BITS: u32 = 64;

/// The program counter of the reset core.
pub const PC_RESET: u64 = 0;

fn is_numbered_name(token: &str, prefix: char) -> bool {
    token.strip_prefix(prefix).is_some_and(|digits| {
        !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
    })
}

/// Whether `token` belongs to the reserved general-purpose register namespace.
///
/// The general-purpose register namespace covers `r` followed by one or more
/// ASCII digits (`r0`, `r63`, `r64`, ...), including out-of-range indices.
#[must_use]
pub fn is_reserved_gpr_name(token: &str) -> bool {
    is_numbered_name(token, 'r')
}

/// Whether `token` belongs to the reserved predicate register namespace.
///
/// The predicate register namespace covers `pt` and `p` followed by one or
/// more ASCII digits (`p0`, `p6`, `p7`, ...), including out-of-range indices.
#[must_use]
pub fn is_reserved_predicate_name(token: &str) -> bool {
    token == "pt" || is_numbered_name(token, 'p')
}

/// Whether `token` is a reserved register name of the ISA.
///
/// Both the general-purpose register namespace (`r<digits>`) and the predicate
/// register namespace (`p<digits>` and `pt`) are reserved words across the ISA.
/// Reserving these namespaces ensures unambiguous operand dispatch (such as
/// distinguishing register operands from immediates) and prevents future
/// symbols or labels from colliding with register names.
#[must_use]
pub fn is_reserved_register_name(token: &str) -> bool {
    is_reserved_gpr_name(token) || is_reserved_predicate_name(token)
}
