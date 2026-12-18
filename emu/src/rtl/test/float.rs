use isa::test_utils::{LoadFields, add, add_imm, load};
use isa::{
    AccessWidth, AddressSpace, CachePolicy, Extension, Instruction,
    PREDICATE_TRUE, RoundingMode, Type,
};
use iss::memory::Memory;

use super::super::{SimConfig, diff_program};

const ROUNDINGS: [RoundingMode; 5] = [
    RoundingMode::Rne,
    RoundingMode::Rtz,
    RoundingMode::Rdn,
    RoundingMode::Rup,
    RoundingMode::Rmm,
];

// Each format lists the same 26 boundary classes: +/-0, +/-minSub, +/-maxSub,
// +/-minNorm, +/-(1-ulp), +/-1, +/-(1+ulp), +/-halfUlp(1), +/-halfUlp(maxFin),
// +/-maxFin, +/-Inf, qNaN, payload qNaN, +/-sNaN.
const F32_BOUNDARY: [u32; 26] = [
    0x0000_0000,
    0x8000_0000,
    0x0000_0001,
    0x8000_0001,
    0x007f_ffff,
    0x807f_ffff,
    0x0080_0000,
    0x8080_0000,
    0x3f7f_ffff,
    0xbf7f_ffff,
    0x3f80_0000,
    0xbf80_0000,
    0x3f80_0001,
    0xbf80_0001,
    0x3380_0000,
    0xb380_0000,
    0x7300_0000,
    0xf300_0000,
    0x7f7f_ffff,
    0xff7f_ffff,
    0x7f80_0000,
    0xff80_0000,
    0x7fc0_0000,
    0xffc1_2345,
    0x7f80_0001,
    0xffbf_ffff,
];

const TF32_BOUNDARY: [u32; 26] = [
    0x0000_0000,
    0x8000_0000,
    0x0000_2000,
    0x8000_2000,
    0x007f_e000,
    0x807f_e000,
    0x0080_0000,
    0x8080_0000,
    0x3f7f_e000,
    0xbf7f_e000,
    0x3f80_0000,
    0xbf80_0000,
    0x3f80_2000,
    0xbf80_2000,
    0x3a00_0000,
    0xba00_0000,
    0x7980_0000,
    0xf980_0000,
    0x7f7f_e000,
    0xff7f_e000,
    0x7f80_0000,
    0xff80_0000,
    0x7fc0_0000,
    0xffc0_2000,
    0x7f80_2000,
    0xffbf_e000,
];

const F16_BOUNDARY: [u32; 26] = [
    0x0000, 0x8000, 0x0001, 0x8001, 0x03ff, 0x83ff, 0x0400, 0x8400, 0x3bff,
    0xbbff, 0x3c00, 0xbc00, 0x3c01, 0xbc01, 0x1000, 0x9000, 0x4c00, 0xcc00,
    0x7bff, 0xfbff, 0x7c00, 0xfc00, 0x7e00, 0xfe01, 0x7c01, 0xfdff,
];

const BF16_BOUNDARY: [u32; 26] = [
    0x0000, 0x8000, 0x0001, 0x8001, 0x007f, 0x807f, 0x0080, 0x8080, 0x3f7f,
    0xbf7f, 0x3f80, 0xbf80, 0x3f81, 0xbf81, 0x3b80, 0xbb80, 0x7b00, 0xfb00,
    0x7f7f, 0xff7f, 0x7f80, 0xff80, 0x7fc0, 0xffc1, 0x7f81, 0xffbf,
];

const F8E5M2_BOUNDARY: [u32; 26] = [
    0x00, 0x80, 0x01, 0x81, 0x03, 0x83, 0x04, 0x84, 0x3b, 0xbb, 0x3c, 0xbc,
    0x3d, 0xbd, 0x30, 0xb0, 0x6c, 0xec, 0x7b, 0xfb, 0x7c, 0xfc, 0x7e, 0xff,
    0x7d, 0xfd,
];

const FORMATS: [(Type, &[u32; 26]); 5] = [
    (Type::F32, &F32_BOUNDARY),
    (Type::Tf32, &TF32_BOUNDARY),
    (Type::F16, &F16_BOUNDARY),
    (Type::Bf16, &BF16_BOUNDARY),
    (Type::F8e5m2, &F8E5M2_BOUNDARY),
];

fn make_add(
    kind: Type,
    rounding: RoundingMode,
    sat: bool,
    rd: usize,
    rs1: usize,
    rs2: usize,
) -> Result<Instruction, String> {
    add(kind, rounding, sat, rd, rs1, rs2).map_err(|e| e.to_string())
}

fn make_add_imm(
    kind: Type,
    rounding: RoundingMode,
    sat: bool,
    rd: usize,
    rs1: usize,
    imm: u32,
) -> Result<Instruction, String> {
    add_imm(kind, rounding, sat, rd, rs1, imm).map_err(|e| e.to_string())
}

fn make_load_const_u64(rd: usize, offset: i32) -> Result<Instruction, String> {
    load(LoadFields {
        space: AddressSpace::Const,
        width: AccessWidth::W64,
        cache: CachePolicy::Ca,
        pred: PREDICATE_TRUE,
        rd,
        base: 0,
        ext: Extension::Zero,
        offset,
    })
    .map_err(|e| e.to_string())
}

#[derive(Clone, Copy)]
struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    const fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

fn noise_mask_for(kind: Type, rng: &mut SplitMix64) -> u64 {
    let raw = rng.next_u64();
    match kind {
        Type::F32 => raw & 0xffff_ffff_0000_0000,
        Type::Tf32 => raw & 0xffff_ffff_0000_1fff,
        Type::F16 | Type::Bf16 => raw & 0xffff_ffff_ffff_0000,
        Type::F8e5m2 => raw & 0xffff_ffff_ffff_ff00,
        _ => 0,
    }
}

fn imm_noise_for(kind: Type, rng: &mut SplitMix64) -> u32 {
    let raw = u32::try_from(rng.next_u64() & 0xffff_ffff)
        .unwrap_or_else(|_| unreachable!());
    match kind {
        Type::Tf32 => raw & 0x0000_1fff,
        Type::F16 | Type::Bf16 => raw & 0xffff_0000,
        Type::F8e5m2 => raw & 0xffff_ff00,
        _ => 0,
    }
}

fn run_boundary_matrix_for_format(
    kind: Type,
    values: &[u32; 26],
) -> Result<(), String> {
    let mut rng = SplitMix64::new(0x55aa_1234_u64 ^ kind.code());
    let mut mem = Memory::new();
    let mut bytes = Vec::with_capacity(values.len() * 8);
    for &val in values {
        let noisy = u64::from(val) | noise_mask_for(kind, &mut rng);
        bytes.extend_from_slice(&noisy.to_le_bytes());
    }
    mem.load(AddressSpace::Const, 0, &bytes)
        .map_err(|e| e.to_string())?;

    let mut prog =
        Vec::with_capacity(values.len() + values.len() * values.len() * 12);
    for idx in 0..values.len() {
        let offset = i32::try_from(idx * 8).map_err(|e| e.to_string())?;
        prog.push(make_load_const_u64(idx + 1, offset)?);
    }

    for i in 0..values.len() {
        for j in 0..values.len() {
            for rounding in ROUNDINGS {
                for sat in [false, true] {
                    prog.push(make_add(kind, rounding, sat, 27, i + 1, j + 1)?);
                }
            }
            let pair_idx = i * values.len() + j;
            let rounding = ROUNDINGS[pair_idx % ROUNDINGS.len()];
            let sat = (pair_idx / ROUNDINGS.len()).is_multiple_of(2);
            let imm = values[j] | imm_noise_for(kind, &mut rng);
            prog.push(make_add_imm(kind, rounding, sat, 28, i + 1, imm)?);
        }
    }

    prog.push(make_add(kind, RoundingMode::Rne, false, 0, 11, 11)?);
    prog.push(make_add_imm(
        kind,
        RoundingMode::Rup,
        true,
        0,
        11,
        values[10],
    )?);

    let diff = diff_program(&prog, mem, &SimConfig::default())?;
    assert_eq!(diff.regs[0], 0);
    Ok(())
}

#[test]
fn boundary_matrix_matches_iss() -> Result<(), String> {
    for (kind, values) in FORMATS {
        run_boundary_matrix_for_format(kind, values)?;
    }
    Ok(())
}

const fn format_layout(kind: Type) -> (u32, u32, u32) {
    match kind {
        Type::F32 => (8, 23, 0),
        Type::Tf32 => (8, 10, 13),
        Type::F16 => (5, 10, 0),
        Type::Bf16 => (8, 7, 0),
        Type::F8e5m2 => (5, 2, 0),
        _ => (0, 0, 0),
    }
}

fn pack_float_bits(
    kind: Type,
    sign: u32,
    exp: u32,
    frac: u32,
    noise_raw: u32,
) -> u32 {
    let (exp_bits, frac_bits, shift) = format_layout(kind);
    let noise = if kind == Type::Tf32 {
        noise_raw & 0x1fff
    } else {
        0
    };
    (((sign & 1) << (exp_bits + frac_bits)) | (exp << frac_bits) | frac)
        << shift
        | noise
}

fn gen_float_bits(kind: Type, rng: &mut SplitMix64) -> u32 {
    let pick = rng.next_u64() % 10;
    let raw = u32::try_from(rng.next_u64() & 0xffff_ffff)
        .unwrap_or_else(|_| unreachable!());
    if pick < 3 {
        return raw;
    }
    let sign = (raw >> 31) & 1;
    let (exp_bits, frac_bits, _) = format_layout(kind);
    let exp_max = (1_u32 << exp_bits) - 1;
    let exp = match rng.next_u64() % 6 {
        0 => 0,
        1 => 1,
        2 => exp_max - 1,
        3 => exp_max,
        4 => exp_max / 2,
        _ => (raw >> 16) & exp_max,
    };
    let frac_mask = (1_u32 << frac_bits) - 1;
    let frac = match rng.next_u64() % 4 {
        0 => 0,
        1 => frac_mask,
        _ => raw & frac_mask,
    };
    pack_float_bits(kind, sign, exp, frac, raw)
}

fn gen_float_pair(kind: Type, rng: &mut SplitMix64) -> (u32, u32) {
    if !rng.next_u64().is_multiple_of(4) {
        return (gen_float_bits(kind, rng), gen_float_bits(kind, rng));
    }
    let (exp_bits, frac_bits, _) = format_layout(kind);
    let exp_max = (1_u32 << exp_bits) - 1;
    let frac_mask = (1_u32 << frac_bits) - 1;
    let r1 = u32::try_from(rng.next_u64() & 0xffff_ffff)
        .unwrap_or_else(|_| unreachable!());
    let r2 = u32::try_from(rng.next_u64() & 0xffff_ffff)
        .unwrap_or_else(|_| unreachable!());
    let base_exp = (r1 >> 16) % exp_max;
    let delta = (r2 >> 16) % 3;
    let rhs_exp = base_exp.saturating_sub(delta);
    let sign = (r1 >> 31) & 1;
    let lhs = pack_float_bits(kind, sign, base_exp, r1 & frac_mask, r1);
    let rhs = pack_float_bits(kind, sign ^ 1, rhs_exp, r2 & frac_mask, r2);
    (lhs, rhs)
}

#[test]
fn deterministic_prng_vectors_match_iss() -> Result<(), String> {
    const VECTORS_PER_FORMAT: usize = 600;
    let mut rng = SplitMix64::new(0x0f00_b055_f10a_7001_u64);
    let mut mem = Memory::new();
    let mut bytes = Vec::with_capacity(FORMATS.len() * VECTORS_PER_FORMAT * 16);
    let mut prog = Vec::with_capacity(FORMATS.len() * VECTORS_PER_FORMAT * 3);
    let mut word_offset: i32 = 0;

    for (kind, _) in FORMATS {
        for idx in 0..VECTORS_PER_FORMAT {
            let (lhs_bits, rhs_bits) = gen_float_pair(kind, &mut rng);
            let lhs_word = u64::from(lhs_bits) | noise_mask_for(kind, &mut rng);
            bytes.extend_from_slice(&lhs_word.to_le_bytes());

            let rounding = ROUNDINGS[idx % ROUNDINGS.len()];
            let sat = (idx / ROUNDINGS.len()).is_multiple_of(2);
            let is_addi = idx % 3 == 0;

            prog.push(make_load_const_u64(1, word_offset)?);
            word_offset += 8;
            if is_addi {
                let imm = rhs_bits | imm_noise_for(kind, &mut rng);
                prog.push(make_add_imm(kind, rounding, sat, 3, 1, imm)?);
            } else {
                let rhs_word =
                    u64::from(rhs_bits) | noise_mask_for(kind, &mut rng);
                bytes.extend_from_slice(&rhs_word.to_le_bytes());
                prog.push(make_load_const_u64(2, word_offset)?);
                word_offset += 8;
                prog.push(make_add(kind, rounding, sat, 3, 1, 2)?);
            }
        }
    }

    mem.load(AddressSpace::Const, 0, &bytes)
        .map_err(|e| e.to_string())?;
    let diff = diff_program(&prog, mem, &SimConfig::default())?;
    assert_eq!(diff.regs[0], 0);
    Ok(())
}
