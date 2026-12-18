package funbox.core.fpu

import chisel3._
import chisel3.util._
import funbox.isa._

/** Combinational unpacker ports from 64-bit operand to `FpInternal`. */
class FpUnpackIO extends Bundle {
  val fmtOH = Input(UInt(FpFormatTable.numFormats.W))
  val raw = Input(UInt(IsaConstants.Xlen.W))
  val out = Output(new FpInternal)
}

/** Unpacks supported floating-point formats into `FpInternal`. */
class FpUnpack extends Module {
  val io = IO(new FpUnpackIO)

  private def signBit(s: FpFormatSpec): Bool =
    io.raw(s.totalBits - 1 + s.shift)

  private def expSlice(s: FpFormatSpec): UInt =
    io.raw(s.shift + s.fracBits + s.expBits - 1, s.shift + s.fracBits)

  private def fracSlice(s: FpFormatSpec): UInt =
    io.raw(s.shift + s.fracBits - 1, s.shift)

  private def expIsZero(s: FpFormatSpec): Bool = expSlice(s) === 0.U

  private def expIsAllOnes(s: FpFormatSpec): Bool =
    expSlice(s) === s.expMask.U

  private def fracIsZero(s: FpFormatSpec): Bool =
    if (s.fracBits > 0) fracSlice(s) === 0.U else true.B

  private def fracIsAllOnes(s: FpFormatSpec): Bool =
    if (s.fracBits > 0) fracSlice(s).andR else true.B

  private val sign = FpFormatTable.mux1HGroupedOpt(io.fmtOH, false.B)(s =>
    if (s.hasSign) Some(s.totalBits - 1 + s.shift) else None
  )(signBit)

  private val rawExp8 = FpFormatTable.mux1HGrouped(io.fmtOH)(s =>
    (s.shift + s.fracBits, s.expBits)
  ) { s =>
    val rawExp = expSlice(s)
    if (s.expBits < 8) Cat(0.U((8 - s.expBits).W), rawExp) else rawExp
  }

  private val expZero = FpFormatTable.mux1HGroupedOpt(io.fmtOH, false.B)(s =>
    if (s.hasSubnormal) Some((s.shift + s.fracBits, s.expBits)) else None
  )(expIsZero)

  private val padFrac =
    FpFormatTable.mux1HGroupedOpt(io.fmtOH, 0.U(23.W))(s =>
      if (s.fracBits > 0) Some((s.shift, s.fracBits)) else None
    ) { s =>
      val frac = fracSlice(s)
      if (s.fracBits < 23) Cat(frac, 0.U((23 - s.fracBits).W)) else frac
    }

  private val isZero = FpFormatTable.mux1HGroupedOpt(io.fmtOH, false.B)(s =>
    if (s.hasSubnormal)
      Some(
        (s.shift, s.expBits, s.fracBits, s.nanEncoding == NanEncoding.NegZero)
      )
    else None
  ) { s =>
    val zeroPat = expIsZero(s) && fracIsZero(s)
    if (s.nanEncoding == NanEncoding.NegZero) zeroPat && !signBit(s)
    else zeroPat
  }

  private val isInf = FpFormatTable.mux1HGroupedOpt(io.fmtOH, false.B)(s =>
    if (s.hasInf) Some((s.shift, s.expBits, s.fracBits)) else None
  )(s => expIsAllOnes(s) && fracIsZero(s))

  private val isNaN = FpFormatTable.mux1HGroupedOpt(io.fmtOH, false.B)(s =>
    if (s.hasNaN)
      Some((s.shift, s.expBits, s.fracBits, s.hasSign, s.nanEncoding))
    else None
  ) { s =>
    s.nanEncoding match {
      case NanEncoding.Ieee    => expIsAllOnes(s) && !fracIsZero(s)
      case NanEncoding.AllOnes => expIsAllOnes(s) && fracIsAllOnes(s)
      case NanEncoding.NegZero => expIsZero(s) && fracIsZero(s) && signBit(s)
      case NanEncoding.None    => false.B
    }
  }

  io.out.sign := sign
  io.out.rawExp := rawExp8
  io.out.expZero := expZero
  io.out.sig := Cat(!expZero, padFrac)
  io.out.isZero := isZero
  io.out.isInf := isInf
  io.out.isNaN := isNaN
}
