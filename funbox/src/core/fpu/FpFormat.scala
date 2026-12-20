package funbox.core.fpu

import chisel3._
import chisel3.util.Mux1H
import funbox.isa._

/** Floating-point operation selector for `Fpu`. */
object FpOp extends ChiselEnum {
  val Add, Cmp = Value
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

/** NaN encoding convention for a floating-point format. */
sealed trait NanEncoding
object NanEncoding {
  case object Ieee extends NanEncoding
  case object AllOnes extends NanEncoding
  case object NegZero extends NanEncoding
  case object None extends NanEncoding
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
    infMag: BigInt,
    hasSign: Boolean = true,
    hasSubnormal: Boolean = true,
    hasInf: Boolean = true,
    hasNegZero: Boolean = true,
    nanEncoding: NanEncoding = NanEncoding.Ieee
) {
  val hasNaN: Boolean = nanEncoding != NanEncoding.None
  val maxExpFracAllOnesIsNaN: Boolean =
    nanEncoding == NanEncoding.AllOnes && fracBits > 0
  val signBitMask: BigInt =
    if (hasSign) BigInt(1) << (totalBits - 1 + shift) else BigInt(0)
  val expMask: Int = (1 << expBits) - 1
  val fracMask: Int = (1 << fracBits) - 1
  val magMask: BigInt = ((BigInt(1) << (expBits + fracBits)) - 1) << shift
  val minRawExp: Int = minExp + bias
  val maxRawExp: Int = maxExp + bias
}

/** Supported floating-point format table. */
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
      opType = OperandType.F8e8m0fnu,
      totalBits = 8,
      expBits = 8,
      fracBits = 0,
      bias = 127,
      minExp = -127,
      maxExp = 127,
      shift = 0,
      canonicalNaN = BigInt("ff", 16),
      maxFinite = BigInt("fe", 16),
      infMag = BigInt(0),
      hasSign = false,
      hasSubnormal = false,
      hasInf = false,
      hasNegZero = false,
      nanEncoding = NanEncoding.AllOnes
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
    ),
    FpFormatSpec(
      opType = OperandType.F8e5m2fnuz,
      totalBits = 8,
      expBits = 5,
      fracBits = 2,
      bias = 16,
      minExp = -15,
      maxExp = 15,
      shift = 0,
      canonicalNaN = BigInt("80", 16),
      maxFinite = BigInt("7f", 16),
      infMag = BigInt(0),
      hasInf = false,
      hasNegZero = false,
      nanEncoding = NanEncoding.NegZero
    ),
    FpFormatSpec(
      opType = OperandType.F8e4m3fn,
      totalBits = 8,
      expBits = 4,
      fracBits = 3,
      bias = 7,
      minExp = -6,
      maxExp = 8,
      shift = 0,
      canonicalNaN = BigInt("7f", 16),
      maxFinite = BigInt("7e", 16),
      infMag = BigInt(0),
      hasInf = false,
      nanEncoding = NanEncoding.AllOnes
    ),
    FpFormatSpec(
      opType = OperandType.F8e4m3fnuz,
      totalBits = 8,
      expBits = 4,
      fracBits = 3,
      bias = 8,
      minExp = -7,
      maxExp = 7,
      shift = 0,
      canonicalNaN = BigInt("80", 16),
      maxFinite = BigInt("7f", 16),
      infMag = BigInt(0),
      hasInf = false,
      hasNegZero = false,
      nanEncoding = NanEncoding.NegZero
    ),
    FpFormatSpec(
      opType = OperandType.F6e3m2fn,
      totalBits = 6,
      expBits = 3,
      fracBits = 2,
      bias = 3,
      minExp = -2,
      maxExp = 4,
      shift = 0,
      canonicalNaN = BigInt(0),
      maxFinite = BigInt("1f", 16),
      infMag = BigInt(0),
      hasInf = false,
      nanEncoding = NanEncoding.None
    ),
    FpFormatSpec(
      opType = OperandType.F6e2m3fn,
      totalBits = 6,
      expBits = 2,
      fracBits = 3,
      bias = 1,
      minExp = 0,
      maxExp = 2,
      shift = 0,
      canonicalNaN = BigInt(0),
      maxFinite = BigInt("1f", 16),
      infMag = BigInt(0),
      hasInf = false,
      nanEncoding = NanEncoding.None
    ),
    FpFormatSpec(
      opType = OperandType.F4e2m1fn,
      totalBits = 4,
      expBits = 2,
      fracBits = 1,
      bias = 1,
      minExp = 0,
      maxExp = 2,
      shift = 0,
      canonicalNaN = BigInt(0),
      maxFinite = BigInt("7", 16),
      infMag = BigInt(0),
      hasInf = false,
      nanEncoding = NanEncoding.None
    )
  )

  val numFormats: Int = specs.length

  /** Compile-time bitmask aligned with `specs` for a static format attribute.
    */
  def attrMask(pred: FpFormatSpec => Boolean): BigInt =
    specs.zipWithIndex.foldLeft(BigInt(0)) { case (acc, (s, i)) =>
      if (pred(s)) acc | (BigInt(1) << i) else acc
    }

  /** Evaluates a static boolean format attribute directly from `fmtOH`. */
  def attrBit(fmtOH: UInt)(pred: FpFormatSpec => Boolean): Bool = {
    val mask = attrMask(pred)
    val allMask = (BigInt(1) << numFormats) - 1
    if (mask == 0) false.B
    else if (mask == allMask) true.B
    else (fmtOH & mask.U(numFormats.W)).orR
  }

  /** Synthesizes a compile-time constant table bit-by-bit from `fmtOH` using
    * per-bit OR masks instead of a wide `Mux1H`. Supports both unsigned and
    * two's-complement negative `BigInt` values.
    */
  def constByFmt(fmtOH: UInt, width: Int)(fn: FpFormatSpec => BigInt): UInt = {
    val values = specs.map(fn)
    val allMask = (BigInt(1) << numFormats) - 1
    VecInit((0 until width).map { bit =>
      val mask = values.zipWithIndex.foldLeft(BigInt(0)) { case (acc, (v, i)) =>
        if (v.testBit(bit)) acc | (BigInt(1) << i) else acc
      }
      if (mask == 0) false.B
      else if (mask == allMask) true.B
      else (fmtOH & mask.U(numFormats.W)).orR
    }).asUInt
  }

  private def groupByKey[K](
      key: FpFormatSpec => Option[K]
  ): Vector[(K, BigInt, FpFormatSpec)] =
    specs.zipWithIndex.foldLeft(Vector.empty[(K, BigInt, FpFormatSpec)]) {
      case (acc, (s, i)) =>
        key(s) match {
          case None    => acc
          case Some(k) =>
            val bit = BigInt(1) << i
            val idx = acc.indexWhere(_._1 == k)
            if (idx >= 0) {
              val (ek, mask, rep) = acc(idx)
              acc.updated(idx, (ek, mask | bit, rep))
            } else {
              acc :+ (k, bit, s)
            }
        }
    }

  /** Groups `specs` by a compile-time equivalence key, OR-reduces each group's
    * `fmtOH` bits into one select bit, and selects via a narrower `Mux1H`.
    */
  def mux1HGrouped[K, T <: Data](fmtOH: UInt)(
      key: FpFormatSpec => K
  )(value: FpFormatSpec => T): T = {
    val groups = groupByKey(s => Some(key(s)))
    if (groups.size == 1) {
      value(groups.head._3)
    } else {
      Mux1H(groups.map { case (_, mask, rep) =>
        ((fmtOH & mask.U(numFormats.W)).orR) -> value(rep)
      })
    }
  }

  /** Like `mux1HGrouped`, excluding formats whose key is `None` (defaulting to
    * `zero`).
    */
  def mux1HGroupedOpt[K, T <: Data](fmtOH: UInt, zero: => T)(
      key: FpFormatSpec => Option[K]
  )(value: FpFormatSpec => T): T = {
    val groups = groupByKey(key)
    if (groups.isEmpty) {
      zero
    } else if (groups.size == 1) {
      val (_, mask, rep) = groups.head
      Mux((fmtOH & mask.U(numFormats.W)).orR, value(rep), zero)
    } else {
      Mux1H(groups.map { case (_, mask, rep) =>
        ((fmtOH & mask.U(numFormats.W)).orR) -> value(rep)
      })
    }
  }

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
