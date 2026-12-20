use isa::Instruction;

use super::{TestResult, assert_error};
use crate::{SourceErrorKind as Kind, assemble, text};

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

#[test]
fn documented_stores_round_trip() -> TestResult {
    let cases = [
        (
            "@p0 global[r2+4] = store.wb r1 : u32",
            "@p0 global[r2+4] = store r1 : u32",
            0x309a_8002_0400_0004_u64,
        ),
        (
            "global[r2+4] = store r1 : u32",
            "global[r2+4] = store r1 : u32",
            0x309a_f002_0400_0004,
        ),
        (
            "@pt global[r2+4] = store.wb r1 : s32",
            "global[r2+4] = store r1 : u32",
            0x309a_f002_0400_0004,
        ),
        (
            "@p0 global[r2+4] = store.cg r1 : u32",
            "@p0 global[r2+4] = store.cg r1 : u32",
            0x3098_8002_0400_0004,
        ),
        (
            "global[r1] = store.wt r2 : u64",
            "global[r1] = store.wt r2 : u64",
            0x309f_7001_0800_0000,
        ),
        (
            "@pt local[r62-1] = store.wt r63 : s64",
            "local[r62-1] = store.wt r63 : u64",
            0x30bf_703e_fcff_ffff,
        ),
        (
            "@p0 generic[r0] = store r0 : u8",
            "@p0 generic[r0] = store r0 : u8",
            0x3082_8000_0000_0000,
        ),
        (
            "@p6 shared[r8+8388607] = store.cs r7 : u16",
            "@p6 shared[r8+8388607] = store.cs r7 : u16",
            0x30a5_6008_1c7f_ffff,
        ),
        (
            "@!p6 global[r2+4] = store r1 : u32",
            "@!p6 global[r2+4] = store r1 : u32",
            0x309a_e002_0600_0004,
        ),
        (
            "@!pt global[r2+4] = store r1 : u32",
            "@!pt global[r2+4] = store r1 : u32",
            0x309a_f002_0600_0004,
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
fn store_allows_whitespace_inside_lhs_address_brackets() -> TestResult {
    let inst = assembled("@p0 global[ r2 + 4 ] = store r1 : u32")?;
    assert_eq!(inst.word(), 0x309a_8002_0400_0004_u64);
    assert_eq!(text(&inst), "@p0 global[r2+4] = store r1 : u32");
    Ok(())
}

#[test]
fn store_types_encode_width_and_normalize_to_unsigned() -> TestResult {
    let cases = [
        ("u8", "u8", 0_u64),
        ("u16", "u16", 1),
        ("u32", "u32", 2),
        ("u64", "u64", 3),
        ("s8", "u8", 0),
        ("s16", "u16", 1),
        ("s32", "u32", 2),
        ("s64", "u64", 3),
        ("f16", "u16", 1),
        ("bf16", "u16", 1),
        ("f32", "u32", 2),
        ("tf32", "u32", 2),
        ("f8e8m0fnu", "u8", 0),
        ("f8e5m2", "u8", 0),
        ("f8e5m2fnuz", "u8", 0),
        ("f8e4m3fn", "u8", 0),
        ("f8e4m3fnuz", "u8", 0),
    ];

    for (written, canonical, width_code) in cases {
        let src = format!("@p0 generic[r2] = store r1 : {written}");
        let instruction = assembled(&src)?;
        let word = 0x3082_8000_0000_0000 | width_code << 50 | 2 << 32 | 1 << 26;

        assert_eq!(instruction.word(), word, "{src:?}");
        assert_eq!(
            text(&instruction),
            format!("@p0 generic[r2] = store r1 : {canonical}")
        );
    }

    Ok(())
}

#[test]
fn invalid_store_modifiers_report_column() -> TestResult {
    let cases = [
        (
            "@p0 const[r2] = store r1 : u32",
            5,
            Kind::UnsupportedSpace("const".to_owned()),
        ),
        (
            "@p0 param[r2] = store r1 : u32",
            5,
            Kind::UnsupportedSpace("param".to_owned()),
        ),
        (
            "@p0 [r2] = store r1 : u32",
            5,
            Kind::Expected("an address space".to_owned()),
        ),
        (
            "[r2] = store r1 : u32",
            1,
            Kind::Expected("an address space".to_owned()),
        ),
        (
            "@p0 global[r2] = store.ca r1 : u32",
            24,
            Kind::UnsupportedCache("ca".to_owned()),
        ),
        (
            "@p0 global[r2] = store.lu r1 : u32",
            24,
            Kind::UnsupportedCache("lu".to_owned()),
        ),
        (
            "@p0 global[r2] = store.cv r1 : u32",
            24,
            Kind::UnsupportedCache("cv".to_owned()),
        ),
        (
            "@p0 generic[r2] = store r1 : bool",
            30,
            Kind::UnsupportedType("bool".to_owned()),
        ),
        (
            "@p0 generic[r2] = store r1 : f4e2m1fn",
            30,
            Kind::UnsupportedType("f4e2m1fn".to_owned()),
        ),
    ];

    for (source, column, kind) in cases {
        assert_error(source, 1, column, &kind)?;
    }

    Ok(())
}
