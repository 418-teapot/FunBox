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

/** Unpacks supported IEEE-754 float formats into `FpInternal`. */
class FpUnpack extends Module {
  val io = IO(new FpUnpackIO)

  private val specs = FpFormatTable.specs

  private val perFormat = specs.map { s =>
    val bits = (io.raw >> s.shift)(s.totalBits - 1, 0)
    val sign = bits(s.totalBits - 1)
    val rawExp = bits(s.totalBits - 2, s.fracBits)
    val rawExp8 =
      if (s.expBits < 8) Cat(0.U((8 - s.expBits).W), rawExp)
      else rawExp
    val frac = bits(s.fracBits - 1, 0)
    val padFrac =
      if (s.fracBits < 23) Cat(frac, 0.U((23 - s.fracBits).W))
      else frac
    val expZero = rawExp === 0.U
    val expAllOnes = rawExp === s.expMask.U
    val fracZero = frac === 0.U
    (sign, expZero, expAllOnes, fracZero, padFrac, rawExp8)
  }

  private val sign = Mux1H(io.fmtOH, perFormat.map(_._1))
  private val expZero = Mux1H(io.fmtOH, perFormat.map(_._2))
  private val expAllOnes = Mux1H(io.fmtOH, perFormat.map(_._3))
  private val fracZero = Mux1H(io.fmtOH, perFormat.map(_._4))
  private val padFrac = Mux1H(io.fmtOH, perFormat.map(_._5))
  private val rawExp8 = Mux1H(io.fmtOH, perFormat.map(_._6))

  private val isZero = expZero && fracZero
  private val isInf = expAllOnes && fracZero
  private val isNaN = expAllOnes && !fracZero

  io.out.sign := sign
  io.out.rawExp := rawExp8
  io.out.expZero := expZero
  io.out.sig := Cat(!expZero, padFrac)
  io.out.isZero := isZero
  io.out.isInf := isInf
  io.out.isNaN := isNaN
}
