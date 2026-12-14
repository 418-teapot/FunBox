package funbox.isa

import chisel3._

/** Architectural widths, register counts, and reset defaults matching `isa`. */
object IsaConstants {
  val InstrWidth = 64
  val InstrBytes = 8
  val PcWidth = 64
  val Xlen = 64
  val GprCount = 64
  val GprAddrWidth = 6
  val GprZero = 0
  val PredCount = 8
  val PredAddrWidth = 3
  val PredTrue = 7
  val PcReset = 0L
}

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

/** Instruction field layouts matching the 64-bit ISA formats. */
object Format {
  val Opcode = BitField(63, 55)

  object RR {
    val Type = BitField(54, 50)
    val Rounding = BitField(49, 47)
    val Sat = BitField(46, 46)
    val Rd = BitField(43, 38)
    val Rs1 = BitField(37, 32)
    val Rs2 = BitField(31, 26)
  }

  object RI {
    val Type = BitField(54, 50)
    val Rounding = BitField(49, 47)
    val Sat = BitField(46, 46)
    val Rd = BitField(43, 38)
    val Rs1 = BitField(37, 32)
    val Imm = BitField(31, 0)
  }

  object Load {
    val Space = BitField(54, 52)
    val Width = BitField(51, 50)
    val Cache = BitField(49, 47)
    val Pred = BitField(46, 44)
    val Rd = BitField(43, 38)
    val Base = BitField(37, 32)
    val Ext = BitField(24, 24)
    val Offset = BitField(23, 0)
  }

  object Store {
    val Space = BitField(54, 52)
    val Width = BitField(51, 50)
    val Cache = BitField(49, 47)
    val Pred = BitField(46, 44)
    val Base = BitField(37, 32)
    val Rs = BitField(31, 26)
    val Offset = BitField(23, 0)
  }
}

/** Primary 9-bit instruction opcodes aligned with `isa`. */
object Opcode {
  val Add = 0x01
  val Addi = 0x02
  val Load = 0x03
  val Store = 0x04
}

/** Operand element type encodings; integer types occupy `[0, 7]`. */
object OperandType {
  val U64 = 0
  val S64 = 1
  val U32 = 2
  val S32 = 3
  val U16 = 4
  val S16 = 5
  val U8 = 6
  val S8 = 7
  val F32 = 8
  val Tf32 = 9
  val F16 = 10
  val Bf16 = 11
  val F8e8m0fnu = 12
  val F8e5m2 = 13
  val F8e5m2fnuz = 14
  val F8e4m3fn = 15
  val F8e4m3fnuz = 16
  val F6e3m2fn = 17
  val F6e2m3fn = 18
  val F4e2m1fn = 19
  val Bool = 31

  def isInt(opType: UInt): Bool = opType <= S8.U(Format.RR.Type.width.W)
}

/** Rounding mode encodings for arithmetic instructions. */
object RoundingMode {
  val None = 0
  val Rne = 1
  val Rtz = 2
  val Rdn = 3
  val Rup = 4
  val Rmm = 5
}

/** Memory address space encodings for load/store instructions. */
object AddressSpace {
  val Generic = 0
  val Global = 1
  val Shared = 2
  val Local = 3
  val Const = 4
  val Param = 5
}

/** Memory access width encodings (8-bit to 64-bit). */
object AccessWidth {
  val W8 = 0
  val W16 = 1
  val W32 = 2
  val W64 = 3
}

/** Load value extension mode encodings (zero or sign extension). */
object Extension {
  val Zero = 0
  val Sign = 1
}

/** Cache policy encodings for memory operations. */
object CachePolicy {
  val Ca = 0
  val Cg = 1
  val Cs = 2
  val Lu = 3
  val Cv = 4
  val Wb = 5
  val Wt = 6
}

/** Helper constructors for assembling 64-bit instruction words in tests. */
object Encoding {
  def encodeAdd(
      opType: Int,
      rounding: Int = RoundingMode.None,
      sat: Boolean = false,
      rd: Int,
      rs1: Int,
      rs2: Int
  ): BigInt = {
    Format.Opcode.place(Opcode.Add) |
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
    Format.Opcode.place(Opcode.Addi) |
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
      rd: Int,
      base: Int,
      ext: Int = Extension.Zero,
      offset: Int = 0
  ): BigInt = {
    Format.Opcode.place(Opcode.Load) |
      Format.Load.Space.place(space) |
      Format.Load.Width.place(width) |
      Format.Load.Cache.place(cache) |
      Format.Load.Pred.place(pred) |
      Format.Load.Rd.place(rd) |
      Format.Load.Base.place(base) |
      Format.Load.Ext.place(ext) |
      Format.Load.Offset.place(BigInt(offset))
  }

  def encodeStore(
      space: Int = AddressSpace.Generic,
      width: Int = AccessWidth.W64,
      cache: Int = CachePolicy.Wb,
      pred: Int = IsaConstants.PredTrue,
      base: Int,
      rs: Int,
      offset: Int = 0
  ): BigInt = {
    Format.Opcode.place(Opcode.Store) |
      Format.Store.Space.place(space) |
      Format.Store.Width.place(width) |
      Format.Store.Cache.place(cache) |
      Format.Store.Pred.place(pred) |
      Format.Store.Base.place(base) |
      Format.Store.Rs.place(rs) |
      Format.Store.Offset.place(BigInt(offset))
  }
}
