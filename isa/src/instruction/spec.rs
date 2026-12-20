//! The instructions of the core and their static definitions.

use super::WordBuilder;
use super::format::{
    ElementKind, ElementSpec, FieldKind, FieldSpec, FormatSpec, GuardSpec,
    ModifierSpec, SlotSpec, SyntaxSpec,
};

/// High-level functional category of an instruction.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Category {
    /// Integer and floating-point arithmetic instructions.
    Arithmetic,
    /// Memory load and store instructions.
    Memory,
    /// Predicate-producing comparison instructions.
    Comparison,
    /// Control-flow and program termination instructions.
    Control,
}

/// The operation an instruction performs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operation {
    /// Add two typed operands.
    Add,
    /// Load from memory.
    Load,
    /// Store to memory.
    Store,
    /// Compare two typed operands into a predicate.
    Cmp,
    /// Branch by a signed instruction-count offset.
    Br,
    /// Halt execution.
    Exit,
}

/// The static definition of one instruction.
#[derive(Debug)]
pub struct InstructionSpec {
    /// Unique identifier of this instruction encoding (e.g. `"Add"`, `"Addi"`).
    pub id: &'static str,
    /// The mnemonic of the instruction.
    pub name: &'static str,
    /// Short one-line summary of the instruction for documentation.
    pub summary: &'static str,
    /// Functional category of the instruction.
    pub category: Category,
    /// The operation the instruction performs.
    pub operation: Operation,
    /// The format that states the layout of the instruction.
    pub format: &'static FormatSpec,
    /// The value the opcode field of the format carries.
    pub opcode: u64,
}

impl InstructionSpec {
    /// The bits every word of the instruction carries as [`Self::pattern`]
    /// states; reserved bits stay out, so any value decodes there.
    #[must_use]
    pub const fn mask(&self) -> u64 {
        let fields = self.format.fields;
        let mut mask = 0;
        let mut index = 0;

        while index < fields.len() {
            if matches!(fields[index].kind, FieldKind::Opcode) {
                mask |= fields[index].mask();
            }
            index += 1;
        }

        mask
    }

    /// The bits every word of the instruction carries, which identify it among
    /// the instructions of the ISA.
    #[must_use]
    pub const fn pattern(&self) -> u64 {
        let fields = self.format.fields;
        let mut index = 0;

        while index < fields.len() {
            if matches!(fields[index].kind, FieldKind::Opcode) {
                return self.opcode << fields[index].lsb;
            }
            index += 1;
        }

        0
    }

    /// The field of the format called `name`, if the format has one.
    #[must_use]
    pub fn field(&self, name: &str) -> Option<&'static FieldSpec> {
        let fields: &'static [FieldSpec] = self.format.fields;

        fields.iter().find(|field| field.name == name)
    }

    /// The builder of a word for the instruction, holding its fixed bits.
    #[must_use]
    pub const fn builder(&'static self) -> WordBuilder {
        WordBuilder::new(self)
    }
}

const fn field(
    name: &'static str,
    msb: u32,
    lsb: u32,
    kind: FieldKind,
) -> FieldSpec {
    FieldSpec {
        name,
        msb,
        lsb,
        kind,
    }
}

const fn opt_mod(field: &'static str) -> ModifierSpec {
    ModifierSpec {
        field,
        required: false,
    }
}

const fn req_mod(field: &'static str) -> ModifierSpec {
    ModifierSpec {
        field,
        required: true,
    }
}

/// The two-register format: `rd` receives the sum of `rs1` and `rs2`.
static FORMAT_RR: FormatSpec = FormatSpec {
    name: "RR",
    syntax: SyntaxSpec {
        guard: None,
        lhs: &[SlotSpec::Field("rd")],
        modifiers: &[opt_mod("rounding"), opt_mod("sat")],
        operands: &[SlotSpec::Field("rs1"), SlotSpec::Field("rs2")],
        suffix: Some(SlotSpec::Field("type")),
    },
    fields: &[
        field("opcode", 63, 55, FieldKind::Opcode),
        field("type", 54, 50, FieldKind::Type),
        field("rounding", 49, 47, FieldKind::Rounding),
        field("sat", 46, 46, FieldKind::Bool),
        field("reserved0", 45, 44, FieldKind::Reserved),
        field("rd", 43, 38, FieldKind::Gpr),
        field("rs1", 37, 32, FieldKind::Gpr),
        field("rs2", 31, 26, FieldKind::Gpr),
        field("reserved1", 25, 0, FieldKind::Reserved),
    ],
    elements: &[],
};

/// The register-immediate format: `rd` receives the sum of `rs1` and `imm`.
static FORMAT_RI: FormatSpec = FormatSpec {
    name: "RI",
    syntax: SyntaxSpec {
        guard: None,
        lhs: &[SlotSpec::Field("rd")],
        modifiers: &[opt_mod("rounding"), opt_mod("sat")],
        operands: &[SlotSpec::Field("rs1"), SlotSpec::Field("imm")],
        suffix: Some(SlotSpec::Field("type")),
    },
    fields: &[
        field("opcode", 63, 55, FieldKind::Opcode),
        field("type", 54, 50, FieldKind::Type),
        field("rounding", 49, 47, FieldKind::Rounding),
        field("sat", 46, 46, FieldKind::Bool),
        field("reserved0", 45, 44, FieldKind::Reserved),
        field("rd", 43, 38, FieldKind::Gpr),
        field("rs1", 37, 32, FieldKind::Gpr),
        field("imm", 31, 0, FieldKind::Immediate),
    ],
    elements: &[],
};

/// The load format: `rd` receives memory at `base + offset` in `space`.
static FORMAT_LOAD: FormatSpec = FormatSpec {
    name: "Load",
    syntax: SyntaxSpec {
        guard: Some(GuardSpec {
            pred: "pred",
            inverted: Some("pred_inv"),
        }),
        lhs: &[SlotSpec::Field("rd")],
        modifiers: &[opt_mod("cache")],
        operands: &[SlotSpec::Element("address")],
        suffix: Some(SlotSpec::Element("access_type")),
    },
    fields: &[
        field("opcode", 63, 55, FieldKind::Opcode),
        field("space", 54, 52, FieldKind::Space),
        field("width", 51, 50, FieldKind::Width),
        field("cache", 49, 47, FieldKind::Cache),
        field("pred", 46, 44, FieldKind::Predicate),
        field("rd", 43, 38, FieldKind::Gpr),
        field("base", 37, 32, FieldKind::Gpr),
        field("reserved", 31, 26, FieldKind::Reserved),
        field("pred_inv", 25, 25, FieldKind::Bool),
        field("ext", 24, 24, FieldKind::Extension),
        field("offset", 23, 0, FieldKind::Offset),
    ],
    elements: &[
        ElementSpec {
            label: "access_type",
            kind: ElementKind::AccessType {
                width: "width",
                extension: Some("ext"),
            },
        },
        ElementSpec {
            label: "address",
            kind: ElementKind::Address {
                space: "space",
                base: "base",
                offset: "offset",
            },
        },
    ],
};

/// The store format: `rs` is stored to memory at `base + offset` in `space`.
static FORMAT_STORE: FormatSpec = FormatSpec {
    name: "Store",
    syntax: SyntaxSpec {
        guard: Some(GuardSpec {
            pred: "pred",
            inverted: Some("pred_inv"),
        }),
        lhs: &[SlotSpec::Element("address")],
        modifiers: &[opt_mod("cache")],
        operands: &[SlotSpec::Field("rs")],
        suffix: Some(SlotSpec::Element("type")),
    },
    fields: &[
        field("opcode", 63, 55, FieldKind::Opcode),
        field("space", 54, 52, FieldKind::Space),
        field("width", 51, 50, FieldKind::Width),
        field("cache", 49, 47, FieldKind::Cache),
        field("pred", 46, 44, FieldKind::Predicate),
        field("reserved0", 43, 38, FieldKind::Reserved),
        field("base", 37, 32, FieldKind::Gpr),
        field("rs", 31, 26, FieldKind::Gpr),
        field("pred_inv", 25, 25, FieldKind::Bool),
        field("reserved1", 24, 24, FieldKind::Reserved),
        field("offset", 23, 0, FieldKind::Offset),
    ],
    elements: &[
        ElementSpec {
            label: "type",
            kind: ElementKind::AccessType {
                width: "width",
                extension: None,
            },
        },
        ElementSpec {
            label: "address",
            kind: ElementKind::Address {
                space: "space",
                base: "base",
                offset: "offset",
            },
        },
    ],
};

/// The two-register compare format: `pd` receives the comparison of `rs1` and
/// `rs2`.
static FORMAT_CMP_RR: FormatSpec = FormatSpec {
    name: "CmpRR",
    syntax: SyntaxSpec {
        guard: None,
        lhs: &[SlotSpec::Field("pd")],
        modifiers: &[req_mod("cond")],
        operands: &[SlotSpec::Field("rs1"), SlotSpec::Field("rs2")],
        suffix: Some(SlotSpec::Field("type")),
    },
    fields: &[
        field("opcode", 63, 55, FieldKind::Opcode),
        field("type", 54, 50, FieldKind::Type),
        field("cond", 49, 46, FieldKind::Condition),
        field("reserved0", 45, 41, FieldKind::Reserved),
        field("pd", 40, 38, FieldKind::Predicate),
        field("rs1", 37, 32, FieldKind::Gpr),
        field("rs2", 31, 26, FieldKind::Gpr),
        field("reserved1", 25, 0, FieldKind::Reserved),
    ],
    elements: &[],
};

/// The register-immediate compare format: `pd` receives the comparison of `rs1`
/// and `imm`.
static FORMAT_CMP_RI: FormatSpec = FormatSpec {
    name: "CmpRI",
    syntax: SyntaxSpec {
        guard: None,
        lhs: &[SlotSpec::Field("pd")],
        modifiers: &[req_mod("cond")],
        operands: &[SlotSpec::Field("rs1"), SlotSpec::Field("imm")],
        suffix: Some(SlotSpec::Field("type")),
    },
    fields: &[
        field("opcode", 63, 55, FieldKind::Opcode),
        field("type", 54, 50, FieldKind::Type),
        field("cond", 49, 46, FieldKind::Condition),
        field("reserved0", 45, 41, FieldKind::Reserved),
        field("pd", 40, 38, FieldKind::Predicate),
        field("rs1", 37, 32, FieldKind::Gpr),
        field("imm", 31, 0, FieldKind::Immediate),
    ],
    elements: &[],
};

/// The branch format: conditionally branches by a signed instruction-count
/// `offset`.
static FORMAT_BR: FormatSpec = FormatSpec {
    name: "Br",
    syntax: SyntaxSpec {
        guard: Some(GuardSpec {
            pred: "pred",
            inverted: Some("pred_inv"),
        }),
        lhs: &[],
        modifiers: &[],
        operands: &[SlotSpec::Field("offset")],
        suffix: None,
    },
    fields: &[
        field("opcode", 63, 55, FieldKind::Opcode),
        field("reserved0", 54, 47, FieldKind::Reserved),
        field("pred", 46, 44, FieldKind::Predicate),
        field("reserved1", 43, 26, FieldKind::Reserved),
        field("pred_inv", 25, 25, FieldKind::Bool),
        field("reserved2", 24, 24, FieldKind::Reserved),
        field("offset", 23, 0, FieldKind::Offset),
    ],
    elements: &[],
};

/// The exit format: halts program execution unconditionally.
static FORMAT_EXIT: FormatSpec = FormatSpec {
    name: "Exit",
    syntax: SyntaxSpec {
        guard: None,
        lhs: &[],
        modifiers: &[],
        operands: &[],
        suffix: None,
    },
    fields: &[
        field("opcode", 63, 55, FieldKind::Opcode),
        field("reserved", 54, 0, FieldKind::Reserved),
    ],
    elements: &[],
};

/// The `add` instruction, in the two-register format.
pub static ADD_RR: InstructionSpec = InstructionSpec {
    id: "Add",
    name: "add",
    summary: "Add two register operands.",
    category: Category::Arithmetic,
    operation: Operation::Add,
    format: &FORMAT_RR,
    opcode: 0x01,
};

/// The `add` instruction, in the register-immediate format.
pub static ADD_RI: InstructionSpec = InstructionSpec {
    id: "Addi",
    name: "add",
    summary: "Add a register operand and a 32-bit immediate.",
    category: Category::Arithmetic,
    operation: Operation::Add,
    format: &FORMAT_RI,
    opcode: 0x02,
};

/// The `load` instruction, in the load format.
pub static LOAD: InstructionSpec = InstructionSpec {
    id: "Load",
    name: "load",
    summary: "Load a value from memory.",
    category: Category::Memory,
    operation: Operation::Load,
    format: &FORMAT_LOAD,
    opcode: 0x03,
};

/// The `store` instruction, in the store format.
pub static STORE: InstructionSpec = InstructionSpec {
    id: "Store",
    name: "store",
    summary: "Store a register value to memory.",
    category: Category::Memory,
    operation: Operation::Store,
    format: &FORMAT_STORE,
    opcode: 0x04,
};

/// The `cmp` instruction, in the two-register format.
pub static CMP_RR: InstructionSpec = InstructionSpec {
    id: "Cmp",
    name: "cmp",
    summary: "Compare two register operands into a predicate.",
    category: Category::Comparison,
    operation: Operation::Cmp,
    format: &FORMAT_CMP_RR,
    opcode: 0x05,
};

/// The `cmp` instruction, in the register-immediate format.
pub static CMP_RI: InstructionSpec = InstructionSpec {
    id: "Cmpi",
    name: "cmp",
    summary: "Compare a register operand and a 32-bit immediate into a predicate.",
    category: Category::Comparison,
    operation: Operation::Cmp,
    format: &FORMAT_CMP_RI,
    opcode: 0x06,
};

/// The `br` instruction, in the branch format.
pub static BR: InstructionSpec = InstructionSpec {
    id: "Br",
    name: "br",
    summary: "Conditionally branch by a signed instruction-count offset.",
    category: Category::Control,
    operation: Operation::Br,
    format: &FORMAT_BR,
    opcode: 0x07,
};

/// The `exit` instruction, in the exit format.
pub static EXIT: InstructionSpec = InstructionSpec {
    id: "Exit",
    name: "exit",
    summary: "Halt program execution.",
    category: Category::Control,
    operation: Operation::Exit,
    format: &FORMAT_EXIT,
    opcode: 0x08,
};

/// Every instruction the core implements.
pub static INSTRUCTIONS: &[&InstructionSpec] = &[
    &ADD_RR, &ADD_RI, &LOAD, &STORE, &CMP_RR, &CMP_RI, &BR, &EXIT,
];

/// The instructions the ISA calls `name`.
pub fn find(name: &str) -> impl Iterator<Item = &'static InstructionSpec> {
    INSTRUCTIONS
        .iter()
        .copied()
        .filter(move |spec| spec.name == name)
}
