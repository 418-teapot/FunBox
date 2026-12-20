use isa::Instruction;

use super::{TestResult, assert_error};
use crate::{SourceErrorKind as Kind, assemble, text};

const OFFSET_MIN: i32 = -8_388_608;
const OFFSET_MAX: i32 = 8_388_607;

fn assembled(src: &str) -> Result<Instruction, Box<dyn std::error::Error>> {
    let mut instructions = assemble(src)?;

    if instructions.len() != 1 {
        return Err(format!(
            "{src:?} assembled to {} instructions",
            instructions.len()
        )
        .into());
    }

    Ok(instructions.remove(0))
}

fn offset_out_of_range(text: &str) -> Kind {
    Kind::OffsetOutOfRange {
        text: text.to_owned(),
        min: OFFSET_MIN,
        max: OFFSET_MAX,
    }
}

#[test]
fn documented_loads_round_trip() -> TestResult {
    let cases = [
        (
            "@p0 r1 = load.ca global[r2+4] : s32",
            "@p0 r1 = load global[r2+4] : s32",
            0x0198_0042_0100_0004_u64,
        ),
        (
            "r1 = load global[r2+4] : s32",
            "r1 = load global[r2+4] : s32",
            0x0198_7042_0100_0004,
        ),
        (
            "@pt r1 = load.ca global[r2+4] : s32",
            "r1 = load global[r2+4] : s32",
            0x0198_7042_0100_0004,
        ),
        (
            "@p0 r1 = load.cg global[r2+4] : s32",
            "@p0 r1 = load.cg global[r2+4] : s32",
            0x0198_8042_0100_0004,
        ),
        (
            "r2 = load.cv global[r1] : s64",
            "r2 = load.cv global[r1] : s64",
            0x019e_7081_0100_0000,
        ),
        (
            "@pt r63 = load.cv param[r62-1] : s64",
            "r63 = load.cv param[r62-1] : s64",
            0x01de_7ffe_01ff_ffff,
        ),
        (
            "@p0 r0 = load generic[r0] : u8",
            "@p0 r0 = load generic[r0] : u8",
            0x0180_0000_0000_0000,
        ),
        (
            "@p3 r5 = load.cg local[r6+16] : u16",
            "@p3 r5 = load.cg local[r6+16] : u16",
            0x01b4_b146_0000_0010,
        ),
        (
            "@p0 r7 = load.lu shared[r8+8388607] : u64",
            "@p0 r7 = load.lu shared[r8+8388607] : u64",
            0x01ad_81c8_007f_ffff,
        ),
        (
            "@p6 r9 = load.cs const[r10-8388608] : u8",
            "@p6 r9 = load.cs const[r10-8388608] : u8",
            0x01c1_624a_0080_0000,
        ),
        (
            "@!p0 r1 = load global[r2+4] : s32",
            "@!p0 r1 = load global[r2+4] : s32",
            0x0198_0042_0300_0004,
        ),
        (
            "@!pt r1 = load global[r2+4] : s32",
            "@!pt r1 = load global[r2+4] : s32",
            0x0198_7042_0300_0004,
        ),
    ];

    for (written, canonical, word) in cases {
        let instruction = assembled(written)?;

        assert_eq!(instruction.word(), word, "{written:?}");
        assert_eq!(text(&instruction), canonical, "{written:?}");

        let decoded = isa::decode(word)?;

        assert_eq!(text(&decoded), canonical);
        assert_eq!(assemble(&text(&decoded))?[0].word(), word);
    }

    Ok(())
}

#[test]
fn load_allows_whitespace_inside_address_brackets() -> TestResult {
    let cases = [
        (
            "@p0 r1 = load global[ r2 + 4 ] : s32",
            "@p0 r1 = load global[r2+4] : s32",
            0x0198_0042_0100_0004_u64,
        ),
        (
            "r2 = load.cv global[ r1 ] : s64",
            "r2 = load.cv global[r1] : s64",
            0x019e_7081_0100_0000,
        ),
        (
            "@pt r63 = load.cv param[ r62 - 0x1 ] : s64",
            "r63 = load.cv param[r62-1] : s64",
            0x01de_7ffe_01ff_ffff,
        ),
    ];

    for (written, canonical, word) in cases {
        let inst = assembled(written)?;
        assert_eq!(inst.word(), word, "{written:?}");
        assert_eq!(text(&inst), canonical, "{written:?}");
    }

    Ok(())
}

#[test]
fn load_types_encode_width_and_extension() -> TestResult {
    let cases = [
        ("u8", "u8", 0_u64, 0_u64),
        ("u16", "u16", 1, 0),
        ("u32", "u32", 2, 0),
        ("u64", "u64", 3, 0),
        ("s8", "s8", 0, 1),
        ("s16", "s16", 1, 1),
        ("s32", "s32", 2, 1),
        ("s64", "s64", 3, 1),
        ("f16", "u16", 1, 0),
        ("bf16", "u16", 1, 0),
        ("f32", "u32", 2, 0),
        ("tf32", "u32", 2, 0),
        ("f8e8m0fnu", "u8", 0, 0),
        ("f8e5m2", "u8", 0, 0),
        ("f8e5m2fnuz", "u8", 0, 0),
        ("f8e4m3fn", "u8", 0, 0),
        ("f8e4m3fnuz", "u8", 0, 0),
    ];

    for (written, canonical, width_code, ext_code) in cases {
        let src = format!("@p0 r1 = load generic[r2] : {written}");
        let instruction = assembled(&src)?;
        let word = 0x0180_0000_0000_0000
            | width_code << 50
            | 1 << 38
            | 2 << 32
            | ext_code << 24;

        assert_eq!(instruction.word(), word, "{src:?}");
        assert_eq!(
            text(&instruction),
            format!("@p0 r1 = load generic[r2] : {canonical}")
        );
    }

    Ok(())
}

#[test]
fn offsets_accept_signed_decimal_and_hexadecimal() -> TestResult {
    let cases = [
        ("[r2]", "[r2]", 0x0000_0000_u64),
        ("[r2+0]", "[r2]", 0x0000_0000),
        ("[r2-0]", "[r2]", 0x0000_0000),
        ("[r2+1]", "[r2+1]", 0x0000_0001),
        ("[r2-1]", "[r2-1]", 0x00ff_ffff),
        ("[r2+8388607]", "[r2+8388607]", 0x007f_ffff),
        ("[r2-8388608]", "[r2-8388608]", 0x0080_0000),
        ("[r2+0x0]", "[r2]", 0x0000_0000),
        ("[r2-0x0]", "[r2]", 0x0000_0000),
        ("[r2+0x7fffff]", "[r2+8388607]", 0x007f_ffff),
        ("[r2-0x1]", "[r2-1]", 0x00ff_ffff),
        ("[r2-0x800000]", "[r2-8388608]", 0x0080_0000),
    ];

    for (written, canonical, low) in cases {
        let src = format!("@p0 r1 = load generic{written} : u32");
        let instruction = assembled(&src)?;

        assert_eq!(instruction.word() & 0x00ff_ffff, low, "{src:?}");
        assert_eq!(
            text(&instruction),
            format!("@p0 r1 = load generic{canonical} : u32")
        );
    }

    Ok(())
}

#[test]
fn invalid_load_modifiers_and_types_report_column() -> TestResult {
    let cases = [
        (
            "@p7 r1 = load generic[r2] : u8",
            2,
            Kind::RegisterOutOfRange("p7".to_owned()),
        ),
        (
            "@!p7 r1 = load generic[r2] : u8",
            3,
            Kind::RegisterOutOfRange("p7".to_owned()),
        ),
        (
            "@pd r1 = load generic[r2] : u8",
            2,
            Kind::InvalidRegister("pd".to_owned()),
        ),
        (
            "@!pd r1 = load generic[r2] : u8",
            3,
            Kind::InvalidRegister("pd".to_owned()),
        ),
        (
            "@p0,r1 = load generic[r2] : u8",
            2,
            Kind::InvalidRegister("p0,r1".to_owned()),
        ),
        (
            "@p0 r1 = load bogus[r2] : u8",
            15,
            Kind::UnknownSpace("bogus".to_owned()),
        ),
        (
            "@p0 r1 = load global[r2] : i32",
            28,
            Kind::UnknownType("i32".to_owned()),
        ),
        (
            "@p0 r1 = load global[r2] : b8",
            28,
            Kind::UnknownType("b8".to_owned()),
        ),
        (
            "@p0 r1 = load generic[r2] : f4e2m1fn",
            29,
            Kind::UnsupportedType("f4e2m1fn".to_owned()),
        ),
        (
            "@p0 r1 = load generic[r2] : bool",
            29,
            Kind::UnsupportedType("bool".to_owned()),
        ),
        (
            "@p0 r1 = load.default global[r2+4] : s32",
            14,
            Kind::UnknownModifier(".default".to_owned()),
        ),
        (
            "@p0 r1 = load.ca.cg global[r2+4] : s32",
            17,
            Kind::DuplicateModifier(".cg".to_owned()),
        ),
    ];

    for (source, column, kind) in cases {
        assert_error(source, 1, column, &kind)?;
    }

    Ok(())
}

#[test]
fn invalid_load_addresses_report_column() -> TestResult {
    let cases = [
        (
            "@p0 r1 = load [r2] : u8",
            15,
            Kind::Expected("an address space".to_owned()),
        ),
        (
            "r1 = load [r2] : u8",
            11,
            Kind::Expected("an address space".to_owned()),
        ),
        (
            "@p0 r1 = load generic : u8",
            15,
            Kind::Expected("\"[\"".to_owned()),
        ),
        (
            "@p0 r1 = load generic[r2+4 : u8",
            27,
            Kind::Expected("\"]\"".to_owned()),
        ),
        (
            "@p0 r1 = load generic[r64+4] : u8",
            23,
            Kind::RegisterOutOfRange("r64".to_owned()),
        ),
        (
            "@p0 r1 = load generic[r2 4] : u8",
            26,
            Kind::Expected("\"+\", \"-\" or \"]\"".to_owned()),
        ),
        (
            "@p0 r1 = load generic[r2+] : u8",
            26,
            Kind::Expected("an offset".to_owned()),
        ),
        (
            "@p0 r1 = load generic[r2+0xg] : u32",
            25,
            Kind::InvalidOffset("+0xg".to_owned()),
        ),
        (
            "@p0 r1 = load generic[r2+8388608] : u32",
            25,
            offset_out_of_range("+8388608"),
        ),
        (
            "@p0 r1 = load generic[r2-8388609] : u32",
            25,
            offset_out_of_range("-8388609"),
        ),
        (
            "@p0 r1 = load generic[r2+0x800000] : u32",
            25,
            offset_out_of_range("+0x800000"),
        ),
        (
            "@p0 r1 = load generic[r2-0x800001] : u32",
            25,
            offset_out_of_range("-0x800001"),
        ),
    ];

    for (source, column, kind) in cases {
        assert_error(source, 1, column, &kind)?;
    }

    Ok(())
}

#[test]
fn load_rejects_store_only_cache_policies_in_assembly() -> TestResult {
    for (source, column, policy) in [
        ("@p0 r1 = load.wb global[r2+4] : s32", 15, "wb"),
        ("@p0 r1 = load.wt global[r2+4] : s32", 15, "wt"),
    ] {
        assert_error(
            source,
            1,
            column,
            &Kind::UnsupportedCache(policy.to_owned()),
        )?;
    }

    Ok(())
}
