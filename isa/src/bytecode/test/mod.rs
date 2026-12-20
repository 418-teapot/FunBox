use crate::bytecode::{self, Error};
use crate::test::TestResult;
use crate::test_utils::{LoadFields, add, add_imm, load};
use crate::{
    AccessWidth, AddressSpace, CachePolicy, Extension, RoundingMode, Type,
};

#[test]
fn the_binary_form_holds_the_words_least_significant_byte_first() -> TestResult
{
    let instructions = vec![
        add(Type::U64, RoundingMode::None, false, 1, 2, 3)?,
        add_imm(Type::U64, RoundingMode::None, false, 1, 2, 0xdead_beef)?,
        load(LoadFields {
            space: AddressSpace::Global,
            width: AccessWidth::W32,
            cache: CachePolicy::Ca,
            pred: 0,
            pred_inv: false,
            rd: 1,
            base: 2,
            ext: Extension::Sign,
            offset: 4,
        })?,
    ];
    let bytes = bytecode::encode(&instructions);

    assert_eq!(
        bytes,
        [
            0x00, 0x00, 0x00, 0x0c, 0x42, 0x00, 0x80, 0x00, 0xef, 0xbe, 0xad,
            0xde, 0x42, 0x00, 0x00, 0x01, 0x04, 0x00, 0x00, 0x01, 0x42, 0x00,
            0x98, 0x01,
        ]
    );
    assert_eq!(bytecode::decode(&bytes)?, instructions);

    // The binary form keeps the reserved bits the text leaves out.
    let instruction = add(Type::F16, RoundingMode::Rne, false, 1, 2, 3)?;
    // The reserved bits of `add` are bits 45..=44 and 25..=0.
    let word = instruction.word() | 0x0000_3000_03ff_ffff;
    let bytes = word.to_le_bytes();
    let decoded = bytecode::decode(&bytes)?;

    assert_eq!(decoded.len(), 1);
    assert_eq!(decoded[0].word(), word);
    assert_eq!(
        bytecode::encode(&decoded),
        bytes,
        "the reserved bits did not survive the binary form"
    );

    Ok(())
}

#[test]
fn a_word_that_is_no_instruction_states_its_offset_and_its_bits() -> TestResult
{
    let mut bytes = bytecode::encode(&[add(
        Type::U64,
        RoundingMode::None,
        false,
        1,
        2,
        3,
    )?]);
    bytes.extend_from_slice(&u64::MAX.to_le_bytes());

    assert_eq!(
        bytecode::decode(&bytes).err(),
        Some(Error::InvalidWord {
            offset: 8,
            word: u64::MAX,
        })
    );

    let error = bytecode::decode(&bytes)
        .err()
        .ok_or("the binary form decoded")?;

    assert_eq!(
        error.to_string(),
        "at byte 8: 0xffffffffffffffff is not an instruction"
    );

    Ok(())
}

#[test]
fn an_unmapped_type_does_not_decode() -> TestResult {
    let instruction = add(Type::U64, RoundingMode::None, false, 1, 2, 3)?;
    // The type field is bits 54..=50, and code 20 is not a type of the ISA.
    let word = (instruction.word() & !(0x1f << 50)) | 20 << 50;

    assert_eq!(
        bytecode::decode(&word.to_le_bytes()).err(),
        Some(Error::InvalidWord { offset: 0, word })
    );

    Ok(())
}

#[test]
fn a_partial_word_states_its_offset() -> TestResult {
    let mut bytes = bytecode::encode(&[add(
        Type::U64,
        RoundingMode::None,
        false,
        1,
        2,
        3,
    )?]);
    bytes.extend_from_slice(&[0_u8; 4]);

    assert_eq!(
        bytecode::decode(&bytes).err(),
        Some(Error::Truncated {
            offset: 8,
            remaining: 4,
        })
    );

    let error = bytecode::decode(&bytes)
        .err()
        .ok_or("the binary form decoded")?;

    assert_eq!(
        error.to_string(),
        "at byte 8: the input ends with 4 of the 8 bytes of a word"
    );

    Ok(())
}
