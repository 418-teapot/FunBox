use super::render;

#[test]
fn renders_all_isa_objects_and_fields() -> Result<(), String> {
    let scala = render()?;

    for expected in [
        "package funbox.isa",
        "object IsaConstants {",
        "val GprCount = 64",
        "val GprAddrWidth = 6",
        "val PredTrue = 7",
        "object Format {",
        "val Opcode = BitField(63, 55)",
        "object RR {",
        "val Rs2 = BitField(31, 26)",
        "object RI {",
        "val Imm = BitField(31, 0)",
        "object Load {",
        "val PredInv = BitField(25, 25)",
        "val Ext = BitField(24, 24)",
        "object Store {",
        "val Rs = BitField(31, 26)",
        "object CmpRR {",
        "val Cond = BitField(49, 46)",
        "val Pd = BitField(40, 38)",
        "object CmpRI {",
        "object Br {",
        "val Pred = BitField(46, 44)",
        "val Offset = BitField(23, 0)",
        "object Exit {",
        "object OpcodeField {",
        "val Vector = BitField(63, 63)",
        "val Group = BitField(62, 60)",
        "val Minor = BitField(59, 55)",
        "object OpcodeGroup {",
        "val Control = 0",
        "val Arithmetic = 1",
        "val Comparison = 2",
        "val Memory = 3",
        "object OpcodeMinor {",
        "val Add = 0",
        "val Addi = 1",
        "val Load = 0",
        "val Store = 1",
        "val Cmp = 0",
        "val Cmpi = 1",
        "val Br = 2",
        "val Exit = 1",
        "object OperandType {",
        "val U64 = 0",
        "val S8 = 7",
        "val Bool = 31",
        "def isInt(opType: UInt): Bool = opType <= S8.U(5.W)",
        "def isFloat(opType: UInt): Bool = opType >= F32.U(5.W) && opType <= F4e2m1fn.U(5.W)",
        "object RoundingMode {",
        "val Rmm = 5",
        "object Condition {",
        "val False = 0",
        "val Oeq = 1",
        "val True = 15",
        "object AddressSpace {",
        "val Param = 5",
        "object AccessWidth {",
        "val W64 = 3",
        "object Extension {",
        "val Sign = 1",
        "object CachePolicy {",
        "val Wt = 6",
    ] {
        assert!(
            scala.contains(expected),
            "missing expected Scala fragment: {expected}"
        );
    }

    assert!(
        !scala.contains("object Opcode {"),
        "flat 9-bit Opcode object must not be generated"
    );
    assert!(
        !scala.contains("Reserved"),
        "reserved fields must be omitted from generated Format objects"
    );

    Ok(())
}
