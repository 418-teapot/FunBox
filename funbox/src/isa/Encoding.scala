package funbox.isa

import chisel3._

/** Inclusive `[msb:lsb]` instruction bit-slice for extraction and encoding. */
final case class BitField(msb: Int, lsb: Int) {
  require(msb >= lsb && lsb >= 0 && msb < IsaConstants.InstrWidth)
  val width: Int = msb - lsb + 1

  def apply(word: UInt): UInt = word(msb, lsb)

  def bit(word: UInt): Bool = {
    require(width == 1)
    word(msb)
  }

  def place(value: BigInt): BigInt =
    (value & ((BigInt(1) << width) - 1)) << lsb
}

/** Helper constructors for assembling 64-bit instruction words in tests. */
object Encoding {
  private def encodeOpcode(group: Int, minor: Int): BigInt =
    OpcodeField.Group.place(group) | OpcodeField.Minor.place(minor)

  def encodeAdd(
      opType: Int,
      rounding: Int = RoundingMode.None,
      sat: Boolean = false,
      rd: Int,
      rs1: Int,
      rs2: Int
  ): BigInt = {
    encodeOpcode(OpcodeGroup.Arithmetic, OpcodeMinor.Add) |
      Format.RR.Type.place(opType) |
      Format.RR.Rounding.place(rounding) |
      Format.RR.Sat.place(if (sat) 1 else 0) |
      Format.RR.Rd.place(rd) |
      Format.RR.Rs1.place(rs1) |
      Format.RR.Rs2.place(rs2)
  }

  def encodeAddi(
      opType: Int,
      rounding: Int = RoundingMode.None,
      sat: Boolean = false,
      rd: Int,
      rs1: Int,
      imm: Long
  ): BigInt = {
    encodeOpcode(OpcodeGroup.Arithmetic, OpcodeMinor.Addi) |
      Format.RI.Type.place(opType) |
      Format.RI.Rounding.place(rounding) |
      Format.RI.Sat.place(if (sat) 1 else 0) |
      Format.RI.Rd.place(rd) |
      Format.RI.Rs1.place(rs1) |
      Format.RI.Imm.place(BigInt(imm))
  }

  def encodeLoad(
      space: Int = AddressSpace.Generic,
      width: Int = AccessWidth.W64,
      cache: Int = CachePolicy.Ca,
      pred: Int = IsaConstants.PredTrue,
      predInv: Boolean = false,
      rd: Int,
      base: Int,
      ext: Int = Extension.Zero,
      offset: Int = 0
  ): BigInt = {
    encodeOpcode(OpcodeGroup.Memory, OpcodeMinor.Load) |
      Format.Load.Space.place(space) |
      Format.Load.Width.place(width) |
      Format.Load.Cache.place(cache) |
      Format.Load.Pred.place(pred) |
      Format.Load.Rd.place(rd) |
      Format.Load.Base.place(base) |
      Format.Load.PredInv.place(if (predInv) 1 else 0) |
      Format.Load.Ext.place(ext) |
      Format.Load.Offset.place(BigInt(offset))
  }

  def encodeStore(
      space: Int = AddressSpace.Generic,
      width: Int = AccessWidth.W64,
      cache: Int = CachePolicy.Wb,
      pred: Int = IsaConstants.PredTrue,
      predInv: Boolean = false,
      base: Int,
      rs: Int,
      offset: Int = 0
  ): BigInt = {
    encodeOpcode(OpcodeGroup.Memory, OpcodeMinor.Store) |
      Format.Store.Space.place(space) |
      Format.Store.Width.place(width) |
      Format.Store.Cache.place(cache) |
      Format.Store.Pred.place(pred) |
      Format.Store.Base.place(base) |
      Format.Store.Rs.place(rs) |
      Format.Store.PredInv.place(if (predInv) 1 else 0) |
      Format.Store.Offset.place(BigInt(offset))
  }

  def encodeCmp(
      opType: Int,
      cond: Int,
      pd: Int,
      rs1: Int,
      rs2: Int
  ): BigInt = {
    encodeOpcode(OpcodeGroup.Comparison, OpcodeMinor.Cmp) |
      Format.CmpRR.Type.place(opType) |
      Format.CmpRR.Cond.place(cond) |
      Format.CmpRR.Pd.place(pd) |
      Format.CmpRR.Rs1.place(rs1) |
      Format.CmpRR.Rs2.place(rs2)
  }

  def encodeCmpi(
      opType: Int,
      cond: Int,
      pd: Int,
      rs1: Int,
      imm: Long
  ): BigInt = {
    encodeOpcode(OpcodeGroup.Comparison, OpcodeMinor.Cmpi) |
      Format.CmpRI.Type.place(opType) |
      Format.CmpRI.Cond.place(cond) |
      Format.CmpRI.Pd.place(pd) |
      Format.CmpRI.Rs1.place(rs1) |
      Format.CmpRI.Imm.place(BigInt(imm))
  }

  def encodeBr(
      pred: Int = IsaConstants.PredTrue,
      predInv: Boolean = false,
      offset: Int = 0
  ): BigInt = {
    encodeOpcode(OpcodeGroup.Control, OpcodeMinor.Br) |
      Format.Br.Pred.place(pred) |
      Format.Br.PredInv.place(if (predInv) 1 else 0) |
      Format.Br.Offset.place(BigInt(offset))
  }

  def encodeExit(): BigInt =
    encodeOpcode(OpcodeGroup.Control, OpcodeMinor.Exit)
}
