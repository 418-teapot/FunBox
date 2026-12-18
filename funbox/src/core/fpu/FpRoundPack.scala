package funbox.core.fpu

import chisel3._
import chisel3.util._
import funbox.isa._

/** Combinational Stage 4 ports for rounding, saturation, and packing. */
class FpRoundPackIO extends Bundle {
  val in = Input(new FpFmaResult)
  val result = Output(UInt(IsaConstants.Xlen.W))
}

/** Combinational Stage 4: IEEE-754 rounding, saturation, and 64-bit packing. */
class FpRoundPack extends Module {
  val io = IO(new FpRoundPackIO)

  private val specs = FpFormatTable.specs

  private val maxRawExp = Mux1H(io.in.fmtOH, specs.map(_.maxRawExp.S(11.W)))
  private val canonicalNaN =
    Mux1H(io.in.fmtOH, specs.map(_.canonicalNaN.U(32.W)))
  private val maxFinite = Mux1H(io.in.fmtOH, specs.map(_.maxFinite.U(32.W)))
  private val infMag = Mux1H(io.in.fmtOH, specs.map(_.infMag.U(32.W)))
  private val signBitMask = Mux1H(io.in.fmtOH, specs.map(_.signBitMask.U(32.W)))

  private val isSubnormalPre = !io.in.extSig(26)
  private val preRoundSig = io.in.extSig

  private val roundParams = specs.map { s =>
    val dropBits = 26 - s.fracBits
    val stepBit = 23 - s.fracBits
    val lsb = preRoundSig(dropBits)
    val guard = preRoundSig(dropBits - 1)
    val sticky = preRoundSig(dropBits - 2, 0) =/= 0.U
    val fracAllOnes =
      if (s.fracBits > 0) preRoundSig(25, dropBits).andR else true.B
    val step25 = (1.U(25.W) << stepBit)(24, 0)
    (lsb, guard, sticky, fracAllOnes, step25)
  }

  private val lsb = Mux1H(io.in.fmtOH, roundParams.map(_._1))
  private val guard = Mux1H(io.in.fmtOH, roundParams.map(_._2))
  private val sticky = Mux1H(io.in.fmtOH, roundParams.map(_._3))
  private val fracAllOnes = Mux1H(io.in.fmtOH, roundParams.map(_._4))
  private val step25 = Mux1H(io.in.fmtOH, roundParams.map(_._5))

  private val inexact = guard || sticky
  private val roundUp = MuxLookup(io.in.rounding, false.B)(
    Seq(
      RoundingMode.Rne.U -> (guard && (sticky || lsb)),
      RoundingMode.Rtz.U -> false.B,
      RoundingMode.Rdn.U -> (io.in.sign && inexact),
      RoundingMode.Rup.U -> (!io.in.sign && inexact),
      RoundingMode.Rmm.U -> guard
    )
  )

  private val truncSig24 = preRoundSig(26, 3)
  private val sigPlusOne = Cat(0.U(1.W), truncSig24) + step25
  private val roundedSig25 =
    Mux(roundUp, sigPlusOne, Cat(0.U(1.W), truncSig24))

  private val normCarry = !isSubnormalPre && roundUp && fracAllOnes
  private val subUpgraded = isSubnormalPre && roundUp && fracAllOnes

  private val expGtMax = io.in.exp > maxRawExp
  private val expEqMax = io.in.exp === maxRawExp
  private val overflow =
    !io.in.isZero && !io.in.isInf && !io.in.isNaN && !isSubnormalPre &&
      (expGtMax || (expEqMax && normCarry))

  private val biasedExpPlus1 = io.in.exp + 1.S(11.W)
  private val encExpSInt = Mux(
    isSubnormalPre,
    Mux(subUpgraded, 1.S(11.W), 0.S(11.W)),
    Mux(normCarry, biasedExpPlus1, io.in.exp)
  )

  private val finiteWord = Mux1H(
    io.in.fmtOH,
    specs.map { s =>
      val encExp = encExpSInt.asUInt(s.expBits - 1, 0)
      val encFrac = roundedSig25(22, 23 - s.fracBits)
      val packedBits = Cat(io.in.sign, encExp, encFrac)
      val shifted =
        if (s.shift > 0) Cat(packedBits, 0.U(s.shift.W)) else packedBits
      val padWidth = 32 - s.totalBits - s.shift
      if (padWidth > 0) Cat(0.U(padWidth.W), shifted) else shifted
    }
  )

  private val signBit = Mux(io.in.sign, signBitMask, 0.U(32.W))
  private val roundToInf = MuxLookup(io.in.rounding, false.B)(
    Seq(
      RoundingMode.Rne.U -> true.B,
      RoundingMode.Rtz.U -> false.B,
      RoundingMode.Rdn.U -> io.in.sign,
      RoundingMode.Rup.U -> !io.in.sign,
      RoundingMode.Rmm.U -> true.B
    )
  )
  private val overflowClampMax = overflow && (io.in.sat || !roundToInf)
  private val overflowMakeInf = overflow && !io.in.sat && roundToInf

  private val res32 = Mux(
    io.in.isNaN,
    canonicalNaN,
    Mux(
      io.in.isInf || overflowMakeInf,
      signBit | infMag,
      Mux(
        overflowClampMax,
        signBit | maxFinite,
        Mux(io.in.isZero, signBit, finiteWord)
      )
    )
  )
  io.result := Cat(0.U(32.W), res32)
}
