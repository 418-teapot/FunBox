package funbox.core.fpu

import chisel3._
import funbox.isa._

/** Floating-point operation selector for `Fpu`. */
object FpOp extends ChiselEnum {
  val Add = Value
}

/** Internal floating-point representation with 24-bit significand and raw
  * biased exponent.
  */
class FpInternal extends Bundle {
  val sign = Bool()
  val rawExp = UInt(8.W)
  val expZero = Bool()
  val sig = UInt(24.W)
  val isZero = Bool()
  val isInf = Bool()
  val isNaN = Bool()
}

/** Static format parameters for supported floating-point encodings. */
final case class FpFormatSpec(
    opType: Int,
    totalBits: Int,
    expBits: Int,
    fracBits: Int,
    bias: Int,
    minExp: Int,
    maxExp: Int,
    shift: Int,
    canonicalNaN: BigInt,
    maxFinite: BigInt,
    infMag: BigInt
) {
  val signBitMask: BigInt = BigInt(1) << (totalBits - 1 + shift)
  val expMask: Int = (1 << expBits) - 1
  val fracMask: Int = (1 << fracBits) - 1
  val minRawExp: Int = minExp + bias
  val maxRawExp: Int = maxExp + bias
}

/** Supported IEEE-754 floating-point format table. */
object FpFormatTable {
  val specs: Seq[FpFormatSpec] = Seq(
    FpFormatSpec(
      opType = OperandType.F32,
      totalBits = 32,
      expBits = 8,
      fracBits = 23,
      bias = 127,
      minExp = -126,
      maxExp = 127,
      shift = 0,
      canonicalNaN = BigInt("7fc00000", 16),
      maxFinite = BigInt("7f7fffff", 16),
      infMag = BigInt("7f800000", 16)
    ),
    FpFormatSpec(
      opType = OperandType.Tf32,
      totalBits = 19,
      expBits = 8,
      fracBits = 10,
      bias = 127,
      minExp = -126,
      maxExp = 127,
      shift = 13,
      canonicalNaN = BigInt("7fc00000", 16),
      maxFinite = BigInt("7f7fe000", 16),
      infMag = BigInt("7f800000", 16)
    ),
    FpFormatSpec(
      opType = OperandType.F16,
      totalBits = 16,
      expBits = 5,
      fracBits = 10,
      bias = 15,
      minExp = -14,
      maxExp = 15,
      shift = 0,
      canonicalNaN = BigInt("7e00", 16),
      maxFinite = BigInt("7bff", 16),
      infMag = BigInt("7c00", 16)
    ),
    FpFormatSpec(
      opType = OperandType.Bf16,
      totalBits = 16,
      expBits = 8,
      fracBits = 7,
      bias = 127,
      minExp = -126,
      maxExp = 127,
      shift = 0,
      canonicalNaN = BigInt("7fc0", 16),
      maxFinite = BigInt("7f7f", 16),
      infMag = BigInt("7f80", 16)
    ),
    FpFormatSpec(
      opType = OperandType.F8e5m2,
      totalBits = 8,
      expBits = 5,
      fracBits = 2,
      bias = 15,
      minExp = -14,
      maxExp = 15,
      shift = 0,
      canonicalNaN = BigInt("7e", 16),
      maxFinite = BigInt("7b", 16),
      infMag = BigInt("7c", 16)
    )
  )

  val numFormats: Int = specs.length

  /** Pre-decodes a 5-bit ISA `OperandType` into a one-hot mask aligned with
    * `specs`.
    */
  def encodeFmtOH(opType: UInt): UInt =
    VecInit(
      specs.map(s => opType === s.opType.U(Format.RR.Type.width.W))
    ).asUInt

  /** Compile-time one-hot literal matching `encodeFmtOH` (0 if unsupported). */
  def fmtOHLit(opType: Int): BigInt = {
    val idx = specs.indexWhere(_.opType == opType)
    if (idx >= 0) BigInt(1) << idx else BigInt(0)
  }
}
