//! Encoding and decoding between instructions and words.

use std::collections::BTreeMap;
use std::fmt;

use super::instruction::Instruction;
use super::rounding::RoundingMode;
use super::spec::{Field, FieldKind, InstructionSpec, Isa, fits, width_mask};
use super::r#type::Type;
use super::word::InstructionWord;

/// Error returned when a word or an instruction does not map.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DecodeError {
    /// The word matches no instruction of the table.
    InvalidEncoding,
    /// The table has the instruction, but this build has no variant for it.
    UnsupportedInstruction(String),
    /// The table has the instruction, but this build cannot encode its
    /// operand.
    UnsupportedOperand(String),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidEncoding => {
                write!(formatter, "not an instruction of the ISA table")
            }
            Self::UnsupportedInstruction(name) => {
                write!(formatter, "unsupported instruction {name:?}")
            }
            Self::UnsupportedOperand(name) => {
                write!(formatter, "unsupported operand {name:?}")
            }
        }
    }
}

impl std::error::Error for DecodeError {}

/// Operand value at the encoding boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Operand {
    Type(Type),
    Rounding(RoundingMode),
    Register(usize),
    Bool(bool),
    Immediate(u32),
}

impl Operand {
    const fn type_of(self) -> Option<Type> {
        match self {
            Self::Type(kind) => Some(kind),
            _ => None,
        }
    }

    const fn rounding_of(self) -> Option<RoundingMode> {
        match self {
            Self::Rounding(mode) => Some(mode),
            _ => None,
        }
    }

    const fn immediate_of(self) -> Option<u32> {
        match self {
            Self::Immediate(value) => Some(value),
            _ => None,
        }
    }

    const fn register_of(self) -> Option<usize> {
        match self {
            Self::Register(index) => Some(index),
            _ => None,
        }
    }

    const fn bool_of(self) -> Option<bool> {
        match self {
            Self::Bool(flag) => Some(flag),
            _ => None,
        }
    }
}

impl Isa {
    /// Returns `None` when the table has no encoding for the instruction, or
    /// when one of its operands does not fit the corresponding field.
    #[must_use]
    pub fn encode(&self, instruction: &Instruction) -> Option<InstructionWord> {
        let spec = self
            .instructions
            .iter()
            .find(|spec| spec.name == instruction.name())?;
        let mut fields: Vec<(&str, Operand)> = Vec::new();

        visit(instruction, |name, operand| fields.push((name, operand)));

        self.encode_fields(spec, &fields)
            .map(InstructionWord::from_bits)
    }

    /// Returns `None` when [`Isa::encode`] does.
    #[must_use]
    pub fn encode_bytes(
        &self,
        instruction: &Instruction,
    ) -> Option<[u8; InstructionWord::BYTES]> {
        self.encode(instruction).map(InstructionWord::to_le_bytes)
    }

    /// Decodes `word` into an instruction of the table.
    ///
    /// # Errors
    ///
    /// Returns [`DecodeError::InvalidEncoding`] when the word is not an
    /// instruction of the table. Returns an unsupported error when the table
    /// names an instruction or an operand that this build lacks.
    pub fn decode(
        &self,
        word: InstructionWord,
    ) -> Result<Instruction, DecodeError> {
        let bits = word.to_bits();
        // The table states non-overlapping encodings, which its tests check,
        // so at most one matches.
        let spec = self
            .instructions
            .iter()
            .find(|spec| bits & spec.mask == spec.pattern)
            .ok_or(DecodeError::InvalidEncoding)?;
        let mut fields: Vec<(&str, Operand)> =
            Vec::with_capacity(spec.fields.len());

        for field in &spec.fields {
            if let Some(operand) = self.decode_field(field, bits)? {
                fields.push((field.name.as_str(), operand));
            }
        }

        build(&spec.name, &fields)
    }

    /// Decodes little-endian `bytes` into an instruction of the table.
    ///
    /// # Errors
    ///
    /// Returns the error [`Isa::decode`] reports.
    pub fn decode_bytes(
        &self,
        bytes: [u8; InstructionWord::BYTES],
    ) -> Result<Instruction, DecodeError> {
        self.decode(InstructionWord::from_le_bytes(bytes))
    }

    fn encode_fields(
        &self,
        spec: &InstructionSpec,
        operands: &[(&str, Operand)],
    ) -> Option<u64> {
        let mut bits = spec.pattern;
        let mut used = vec![false; operands.len()];

        for field in &spec.fields {
            // Fixed bits come from the pattern and reserved bits stay zero, so
            // neither asks the instruction for an operand.
            if matches!(field.kind, FieldKind::Fixed(_) | FieldKind::Reserved) {
                continue;
            }

            let index =
                operands.iter().position(|(name, _)| *name == field.name)?;

            used[index] = true;
            bits |= self.operand_bits(field, operands[index].1)? << field.lsb;
        }

        used.iter().all(|flag| *flag).then_some(bits)
    }

    fn operand_bits(&self, field: &Field, operand: Operand) -> Option<u64> {
        let value = match (field.kind, operand) {
            (FieldKind::Type, Operand::Type(kind)) => {
                self.types.get(kind.name())?.code
            }
            (FieldKind::Rounding, Operand::Rounding(mode)) => {
                *self.roundings.get(mode.name())?
            }
            (FieldKind::Register, Operand::Register(index)) => index as u64,
            (FieldKind::Bool, Operand::Bool(flag)) => u64::from(flag),
            (FieldKind::Immediate, Operand::Immediate(value)) => {
                u64::from(value)
            }
            _ => return None,
        };

        fits(value, field.width).then_some(value)
    }

    fn decode_field(
        &self,
        field: &Field,
        bits: u64,
    ) -> Result<Option<Operand>, DecodeError> {
        let raw = (bits >> field.lsb) & width_mask(field.width);
        let operand = match field.kind {
            FieldKind::Fixed(_) | FieldKind::Reserved => return Ok(None),
            FieldKind::Type => Operand::Type(self.type_of(field, raw)?),
            FieldKind::Rounding => {
                Operand::Rounding(self.rounding_of(field, raw)?)
            }
            FieldKind::Register => Operand::Register(
                usize::try_from(raw)
                    .map_err(|_| DecodeError::InvalidEncoding)?,
            ),
            FieldKind::Bool => Operand::Bool(raw != 0),
            FieldKind::Immediate => Operand::Immediate(
                u32::try_from(raw).map_err(|_| DecodeError::InvalidEncoding)?,
            ),
        };

        Ok(Some(operand))
    }

    fn type_of(&self, field: &Field, code: u64) -> Result<Type, DecodeError> {
        let name = self
            .types
            .iter()
            .find_map(|(name, info)| {
                (info.code == code).then_some(name.as_str())
            })
            .ok_or(DecodeError::InvalidEncoding)?;

        Type::from_name(name).ok_or_else(|| missing_operand(field))
    }

    fn rounding_of(
        &self,
        field: &Field,
        code: u64,
    ) -> Result<RoundingMode, DecodeError> {
        let name = name_of(&self.roundings, code)
            .ok_or(DecodeError::InvalidEncoding)?;

        RoundingMode::from_name(name).ok_or_else(|| missing_operand(field))
    }
}

fn name_of(codes: &BTreeMap<String, u64>, code: u64) -> Option<&str> {
    codes
        .iter()
        .find_map(|(name, value)| (*value == code).then_some(name.as_str()))
}

fn missing_operand(field: &Field) -> DecodeError {
    DecodeError::UnsupportedOperand(field.name.clone())
}

fn visit(
    instruction: &Instruction,
    mut operand: impl FnMut(&'static str, Operand),
) {
    match *instruction {
        Instruction::Add {
            kind,
            rounding,
            sat,
            rd,
            rs1,
            rs2,
        } => {
            operand("type", Operand::Type(kind));
            operand("rounding", Operand::Rounding(rounding));
            operand("sat", Operand::Bool(sat));
            operand("rd", Operand::Register(rd));
            operand("rs1", Operand::Register(rs1));
            operand("rs2", Operand::Register(rs2));
        }
        Instruction::Addi {
            kind,
            rounding,
            sat,
            rd,
            rs1,
            imm,
        } => {
            operand("type", Operand::Type(kind));
            operand("rounding", Operand::Rounding(rounding));
            operand("sat", Operand::Bool(sat));
            operand("rd", Operand::Register(rd));
            operand("rs1", Operand::Register(rs1));
            operand("imm", Operand::Immediate(imm));
        }
    }
}

fn build(
    name: &str,
    fields: &[(&str, Operand)],
) -> Result<Instruction, DecodeError> {
    match name {
        "add" => build_add(fields),
        "addi" => build_addi(fields),
        _ => Err(DecodeError::UnsupportedInstruction(name.to_owned())),
    }
}

fn build_add(fields: &[(&str, Operand)]) -> Result<Instruction, DecodeError> {
    let mut rest = fields.to_vec();
    let kind = take(&mut rest, "type", Operand::type_of)?;
    let rounding = take(&mut rest, "rounding", Operand::rounding_of)?;
    let sat = take(&mut rest, "sat", Operand::bool_of)?;
    let rd = take(&mut rest, "rd", Operand::register_of)?;
    let rs1 = take(&mut rest, "rs1", Operand::register_of)?;
    let rs2 = take(&mut rest, "rs2", Operand::register_of)?;

    if let Some((name, _)) = rest.first() {
        return Err(DecodeError::UnsupportedOperand((*name).to_owned()));
    }

    Ok(Instruction::Add {
        kind,
        rounding,
        sat,
        rd,
        rs1,
        rs2,
    })
}

fn build_addi(fields: &[(&str, Operand)]) -> Result<Instruction, DecodeError> {
    let mut rest = fields.to_vec();
    let kind = take(&mut rest, "type", Operand::type_of)?;
    let rounding = take(&mut rest, "rounding", Operand::rounding_of)?;
    let sat = take(&mut rest, "sat", Operand::bool_of)?;
    let rd = take(&mut rest, "rd", Operand::register_of)?;
    let rs1 = take(&mut rest, "rs1", Operand::register_of)?;
    let imm = take(&mut rest, "imm", Operand::immediate_of)?;

    if let Some((name, _)) = rest.first() {
        return Err(DecodeError::UnsupportedOperand((*name).to_owned()));
    }

    Ok(Instruction::Addi {
        kind,
        rounding,
        sat,
        rd,
        rs1,
        imm,
    })
}

fn take<T>(
    fields: &mut Vec<(&str, Operand)>,
    name: &str,
    pick: impl Fn(Operand) -> Option<T>,
) -> Result<T, DecodeError> {
    let index = fields
        .iter()
        .position(|(key, _)| *key == name)
        .ok_or_else(|| DecodeError::UnsupportedOperand(name.to_owned()))?;
    let (_, operand) = fields.remove(index);

    pick(operand)
        .ok_or_else(|| DecodeError::UnsupportedOperand(name.to_owned()))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use crate::isa::{
        DecodeError, Instruction, InstructionWord, Isa, RoundingMode, Type,
    };
    use crate::regs::COUNT;

    use super::{Field, FieldKind, InstructionSpec, width_mask};

    const TYPES: [Type; 21] = [
        Type::U64,
        Type::I64,
        Type::U32,
        Type::I32,
        Type::U16,
        Type::I16,
        Type::U8,
        Type::I8,
        Type::F32,
        Type::Tf32,
        Type::F16,
        Type::Bf16,
        Type::F8e8m0fnu,
        Type::F8e5m2,
        Type::F8e5m2fnuz,
        Type::F8e4m3fn,
        Type::F8e4m3fnuz,
        Type::F6e3m2fn,
        Type::F6e2m3fn,
        Type::F4e2m1fn,
        Type::Bool,
    ];

    const ROUNDINGS: [RoundingMode; 6] = [
        RoundingMode::None,
        RoundingMode::Rne,
        RoundingMode::Rtz,
        RoundingMode::Rdn,
        RoundingMode::Rup,
        RoundingMode::Rmm,
    ];

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn add(
        kind: Type,
        rounding: RoundingMode,
        sat: bool,
        rd: usize,
        rs1: usize,
        rs2: usize,
    ) -> Instruction {
        Instruction::Add {
            kind,
            rounding,
            sat,
            rd,
            rs1,
            rs2,
        }
    }

    fn addi(
        kind: Type,
        rounding: RoundingMode,
        sat: bool,
        rd: usize,
        rs1: usize,
        imm: u32,
    ) -> Instruction {
        Instruction::Addi {
            kind,
            rounding,
            sat,
            rd,
            rs1,
            imm,
        }
    }

    /// Returns the table entry of `instruction`.
    fn spec_of<'a>(
        isa: &'a Isa,
        instruction: &Instruction,
    ) -> Option<&'a InstructionSpec> {
        isa.instructions
            .iter()
            .find(|spec| spec.name == instruction.name())
    }

    /// Asserts that `instruction` survives the word and the byte form, and
    /// that both byte paths agree with [`InstructionWord`].
    fn assert_round_trip(isa: &Isa, instruction: &Instruction) -> TestResult {
        let word = isa
            .encode(instruction)
            .ok_or("the instruction did not encode")?;
        let bytes = word.to_le_bytes();

        assert_eq!(isa.decode(word), Ok(*instruction));
        assert_eq!(isa.encode_bytes(instruction), Some(bytes));
        assert_eq!(isa.decode_bytes(bytes), Ok(*instruction));

        Ok(())
    }

    /// Returns `word` with the bits of `field` replaced by `value`.
    fn set_field(
        word: InstructionWord,
        field: &Field,
        value: u64,
    ) -> InstructionWord {
        let mask = width_mask(field.width) << field.lsb;
        let bits = (word.to_bits() & !mask) | (value << field.lsb);

        InstructionWord::from_bits(bits)
    }

    /// Returns a code of `field` that the loaded table leaves unmapped and
    /// that the field can hold, when one exists. Every register index, flag
    /// and immediate of the field width maps, and a fixed field carries its
    /// own value, so only `Type` and `Rounding` fields can have one.
    fn unmapped_code(isa: &Isa, field: &Field) -> Option<u64> {
        let codes: Vec<u64> = match field.kind {
            FieldKind::Type => {
                isa.types.values().map(|info| info.code).collect()
            }
            FieldKind::Rounding => isa.roundings.values().copied().collect(),
            FieldKind::Fixed(_)
            | FieldKind::Reserved
            | FieldKind::Register
            | FieldKind::Bool
            | FieldKind::Immediate => return None,
        };
        let used: BTreeSet<u64> = codes.into_iter().collect();

        // The table uses at most `used.len()` codes, so one of the first
        // `used.len() + 1` codes of the width is free unless the table fills
        // the field.
        (0..=width_mask(field.width))
            .take(used.len() + 1)
            .find(|code| !used.contains(code))
    }

    #[test]
    fn every_type_rounding_and_saturation_round_trips() -> TestResult {
        let isa = Isa::load()?;
        let last = COUNT - 1;

        for kind in TYPES {
            for rounding in ROUNDINGS {
                for sat in [false, true] {
                    let samples = [
                        add(kind, rounding, sat, last, 17, 42),
                        addi(kind, rounding, sat, last, 17, 0xdead_beef),
                    ];

                    for instruction in samples {
                        assert_round_trip(&isa, &instruction)?;
                    }
                }
            }
        }

        Ok(())
    }

    #[test]
    fn words_match_the_documented_layout() -> TestResult {
        let isa = Isa::load()?;
        let add = add(Type::U64, RoundingMode::None, false, 1, 2, 3);
        let addi =
            addi(Type::U64, RoundingMode::None, false, 1, 2, 0xdead_beef);

        // opcode 0x01 at bit 55, rd at 38, rs1 at 32, rs2 at 26.
        assert_eq!(
            isa.encode(&add).map(InstructionWord::to_bits),
            Some(0x0080_0042_0c00_0000)
        );
        // opcode 0x02 at bit 55, rd at 38, rs1 at 32, imm at 0.
        assert_eq!(
            isa.encode(&addi).map(InstructionWord::to_bits),
            Some(0x0100_0042_dead_beef)
        );

        Ok(())
    }

    #[test]
    fn type_codes_are_the_codes_of_the_table() -> TestResult {
        let isa = Isa::load()?;

        // The type field of `words_match_the_documented_layout` carries the
        // code the table states for the type: `f8e5m2` moved to 13, the last
        // float to 19, and `bool` to 31, which only a five-bit field holds.
        let cases = [
            (Type::F8e5m2, 0x00b4_8042_0c00_0000_u64),
            (Type::F4e2m1fn, 0x00cc_8042_0c00_0000),
            (Type::Bool, 0x00fc_8042_0c00_0000),
        ];

        for (kind, expected) in cases {
            let instruction = add(kind, RoundingMode::Rne, false, 1, 2, 3);

            assert_eq!(
                isa.encode(&instruction).map(InstructionWord::to_bits),
                Some(expected),
                "the word of a {kind:?} add"
            );
            assert_round_trip(&isa, &instruction)?;
        }

        Ok(())
    }

    #[test]
    fn immediates_keep_their_raw_bits() -> TestResult {
        let isa = Isa::load()?;

        for imm in [0, 1, 0x7fff_ffff, 0x8000_0000, 0xffff_fffe, 0xffff_ffff] {
            let instruction =
                addi(Type::U64, RoundingMode::None, false, 5, 6, imm);

            assert_round_trip(&isa, &instruction)?;
        }

        Ok(())
    }

    #[test]
    fn registers_outside_the_field_do_not_encode() -> TestResult {
        let isa = Isa::load()?;
        let last = COUNT - 1;

        for index in [0, last] {
            let samples = [
                add(Type::U64, RoundingMode::None, false, index, index, index),
                addi(Type::U64, RoundingMode::None, false, index, index, 1),
            ];

            for instruction in samples {
                assert_round_trip(&isa, &instruction)?;
            }
        }

        for (rd, rs1, rs2) in [(COUNT, 2, 3), (1, COUNT, 3), (1, 2, COUNT)] {
            let instruction =
                add(Type::U64, RoundingMode::None, false, rd, rs1, rs2);

            assert_eq!(
                isa.encode(&instruction),
                None,
                "r{rd} r{rs1} r{rs2} encoded"
            );
        }

        for (rd, rs1) in [(COUNT, 2), (1, COUNT)] {
            let instruction =
                addi(Type::U64, RoundingMode::None, false, rd, rs1, 1);

            assert_eq!(isa.encode(&instruction), None, "r{rd} r{rs1} encoded");
        }

        Ok(())
    }

    #[test]
    fn unmapped_field_values_do_not_decode() -> TestResult {
        let isa = Isa::load()?;
        let samples = [
            add(Type::U64, RoundingMode::None, false, 1, 2, 3),
            addi(Type::U64, RoundingMode::None, false, 1, 2, 3),
        ];

        for instruction in samples {
            let name = instruction.name();
            let spec = spec_of(&isa, &instruction)
                .ok_or("the table lacks a sample")?;
            let word =
                isa.encode(&instruction).ok_or("a sample did not encode")?;

            for field in &spec.fields {
                let Some(value) = unmapped_code(&isa, field) else {
                    continue;
                };
                let word = set_field(word, field, value);

                assert_eq!(
                    isa.decode(word),
                    Err(DecodeError::InvalidEncoding),
                    "{name} {} {value:#x} decoded",
                    field.name
                );
            }
        }

        Ok(())
    }

    #[test]
    fn reserved_bits_carry_no_identity() -> TestResult {
        let isa = Isa::load()?;
        let samples = [
            add(Type::U64, RoundingMode::None, false, 1, 2, 3),
            add(Type::F32, RoundingMode::Rne, true, 5, 6, 7),
            addi(Type::I8, RoundingMode::None, false, 1, 2, 3),
            addi(Type::U64, RoundingMode::Rtz, true, 5, 6, 0xdead_beef),
        ];

        for instruction in samples {
            let name = instruction.name();
            let spec = spec_of(&isa, &instruction)
                .ok_or("the table lacks a sample")?;
            let word =
                isa.encode(&instruction).ok_or("a sample did not encode")?;

            for field in &spec.fields {
                if !matches!(field.kind, FieldKind::Reserved) {
                    continue;
                }
                let mask = width_mask(field.width) << field.lsb;

                assert_eq!(
                    word.to_bits() & mask,
                    0,
                    "{name} {} did not encode as zero",
                    field.name
                );

                let ones = set_field(word, field, width_mask(field.width));

                assert_eq!(
                    isa.decode(ones),
                    Ok(instruction),
                    "{name} {} = all ones decoded differently",
                    field.name
                );
            }
        }

        Ok(())
    }

    #[test]
    fn other_fixed_fields_still_carry_identity() -> TestResult {
        let isa = Isa::load()?;
        let samples = [
            add(Type::U64, RoundingMode::None, false, 1, 2, 3),
            addi(Type::U64, RoundingMode::None, false, 1, 2, 3),
        ];

        for instruction in samples {
            let name = instruction.name();
            let spec = spec_of(&isa, &instruction)
                .ok_or("the table lacks a sample")?;
            let word =
                isa.encode(&instruction).ok_or("a sample did not encode")?;

            for field in &spec.fields {
                let FieldKind::Fixed(value) = field.kind else {
                    continue;
                };
                let flipped =
                    set_field(word, field, value ^ width_mask(field.width));

                assert_ne!(
                    isa.decode(flipped),
                    Ok(instruction),
                    "{name} {} carried no identity",
                    field.name
                );
            }
        }

        Ok(())
    }
}
