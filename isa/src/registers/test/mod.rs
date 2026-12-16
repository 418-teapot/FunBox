use super::{
    GPR_COUNT, GPR_ZERO, PC_BITS, PC_RESET, PREDICATE_COUNT, PREDICATE_TRUE,
    is_reserved_register_name,
};

#[test]
fn the_isa_states_the_documented_registers_and_predicates() {
    assert_eq!(GPR_COUNT, 64, "the general-purpose registers of the ISA");
    assert_eq!(GPR_ZERO, 0, "the general-purpose register that holds zero");
    assert_eq!(PREDICATE_COUNT, 8, "the predicates of the ISA");
    assert_eq!(PREDICATE_TRUE, 7, "the predicate that holds true");
}

#[test]
fn the_isa_states_the_documented_program_counter() {
    assert_eq!(PC_BITS, 64, "the width of the program counter in bits");
    assert_eq!(PC_RESET, 0, "the program counter of the reset core");
}

#[test]
fn reserved_register_names_cover_architectural_and_out_of_range_forms() {
    for reserved in [
        "r0",
        "r63",
        "r64",
        "r99999999999999999999999999",
        "p0",
        "p6",
        "p7",
        "p99999999999999999999999999",
        "pt",
    ] {
        assert!(
            is_reserved_register_name(reserved),
            "{reserved:?} should be a reserved register name"
        );
    }

    for non_reserved in [
        "", "r", "p", "x0", "ra", "r-1", "p-1", "pt0", "r1a", "p1a", "R0",
        "PT", "foo", "0x10",
    ] {
        assert!(
            !is_reserved_register_name(non_reserved),
            "{non_reserved:?} should not be a reserved register name"
        );
    }
}
