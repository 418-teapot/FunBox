package funbox.core.fpu

import chisel3._
import chisel3.util._
import funbox.isa._

/** Combinational Stage 4 ports for rounding, saturation, and packing. */
class FpRoundPackIO extends Bundle {
  val in = Input(new FpFmaResult)
  val result = Output(UInt(IsaConstants.Xlen.W))
}

/** Combinational Stage 4: rounding, saturation, and 64-bit packing. */
class FpRoundPack extends Module {
  val io = IO(new FpRoundPackIO)

  private val hasInf = FpFormatTable.attrBit(io.in.fmtOH)(_.hasInf)
  private val hasNaN = FpFormatTable.attrBit(io.in.fmtOH)(_.hasNaN)
  private val hasNegZero = FpFormatTable.attrBit(io.in.fmtOH)(_.hasNegZero)
  private val maxExpFracAllOnesIsNaN =
    FpFormatTable.attrBit(io.in.fmtOH)(_.maxExpFracAllOnesIsNaN)

  private val maxRawExp =
    FpFormatTable.constByFmt(io.in.fmtOH, 11)(s => BigInt(s.maxRawExp)).asSInt
  private val canonicalNaN =
    FpFormatTable.constByFmt(io.in.fmtOH, 32)(_.canonicalNaN)
  private val maxFinite =
    FpFormatTable.constByFmt(io.in.fmtOH, 32)(_.maxFinite)
  private val infMag =
    FpFormatTable.constByFmt(io.in.fmtOH, 32)(_.infMag)
  private val signBitMask =
    FpFormatTable.constByFmt(io.in.fmtOH, 32)(_.signBitMask)

  private val isSubnormalPre = !io.in.sig24(23)
  private val truncSig24 = io.in.sig24

  private val step25 =
    FpFormatTable.constByFmt(io.in.fmtOH, 25)(s =>
      BigInt(1) << (23 - s.fracBits)
    )

  private val inexact = io.in.guard || io.in.sticky
  private val roundUp = MuxLookup(io.in.rounding, false.B)(
    Seq(
      RoundingMode.Rne.U -> (io.in.guard && (io.in.sticky || io.in.lsb)),
      RoundingMode.Rtz.U -> false.B,
      RoundingMode.Rdn.U -> (io.in.sign && inexact),
      RoundingMode.Rup.U -> (!io.in.sign && inexact),
      RoundingMode.Rmm.U -> io.in.guard
    )
  )

  private val sigPlusOne = Cat(0.U(1.W), truncSig24) + step25
  private val roundedSig25 =
    Mux(roundUp, sigPlusOne, Cat(0.U(1.W), truncSig24))

  private val normCarry = !isSubnormalPre && roundUp && io.in.fracAllOnes
  private val subUpgraded = isSubnormalPre && roundUp && io.in.fracAllOnes

  private val expGtMax = io.in.exp > maxRawExp
  private val expEqMax = io.in.exp === maxRawExp
  private val overflowAtMax =
    normCarry ||
      (maxExpFracAllOnesIsNaN &&
        (io.in.fracAllOnes || (io.in.fracMaxMinusOne && roundUp)))
  private val overflow =
    !io.in.isZero && !io.in.isInf && !io.in.isNaN && !isSubnormalPre &&
      (expGtMax || (expEqMax && overflowAtMax))

  private val biasedExpPlus1 = io.in.exp + 1.S(11.W)
  private val encExpSInt = Mux(
    isSubnormalPre,
    Mux(subUpgraded, 1.S(11.W), 0.S(11.W)),
    Mux(normCarry, biasedExpPlus1, io.in.exp)
  )

  private val finiteWord = FpFormatTable.mux1HGrouped(io.in.fmtOH)(s =>
    (s.totalBits, s.expBits, s.fracBits, s.shift, s.hasSign)
  ) { s =>
    val encExp = encExpSInt.asUInt(s.expBits - 1, 0)
    val magBits =
      if (s.fracBits > 0) Cat(encExp, roundedSig25(22, 23 - s.fracBits))
      else encExp
    val packedBits = if (s.hasSign) Cat(io.in.sign, magBits) else magBits
    val shifted =
      if (s.shift > 0) Cat(packedBits, 0.U(s.shift.W)) else packedBits
    val padWidth = 32 - s.totalBits - s.shift
    if (padWidth > 0) Cat(0.U(padWidth.W), shifted) else shifted
  }

  // Only formats without negative zero need explicit zero clamping on subnormal
  // underflow; formats with signed zero already encode `signBit` in `finiteWord`.
  private val preRoundFracZeroNoNegZero =
    FpFormatTable.mux1HGroupedOpt(io.in.fmtOH, false.B)(s =>
      if (!s.hasNegZero && s.hasSubnormal && s.fracBits > 0) Some(s.fracBits)
      else None
    )(s => truncSig24(22, 23 - s.fracBits) === 0.U)
  private val underflowToZero =
    isSubnormalPre && !roundUp && preRoundFracZeroNoNegZero

  // Precompute special-case and overflow outputs in parallel with rounding so
  // `sat` and `roundToInf` do not sit behind `overflow`.
  private val signBit = Mux(io.in.sign, signBitMask, 0.U(32.W))
  private val zeroResult = Mux(hasNegZero, signBit, 0.U(32.W))
  private val roundToInf = MuxLookup(io.in.rounding, false.B)(
    Seq(
      RoundingMode.Rne.U -> true.B,
      RoundingMode.Rtz.U -> false.B,
      RoundingMode.Rdn.U -> io.in.sign,
      RoundingMode.Rup.U -> !io.in.sign,
      RoundingMode.Rmm.U -> true.B
    )
  )
  private val isSpecial = io.in.isNaN || io.in.isInf || io.in.isZero
  private val specialWord = Mux(
    io.in.isNaN,
    canonicalNaN,
    Mux(io.in.isInf, signBit | infMag, zeroResult)
  )
  private val overflowWord = Mux(
    !hasNaN || io.in.sat || !roundToInf,
    signBit | maxFinite,
    Mux(hasInf, signBit | infMag, canonicalNaN)
  )
  private val normalWord = Mux(underflowToZero, 0.U(32.W), finiteWord)
  private val res32 =
    Mux(isSpecial, specialWord, Mux(overflow, overflowWord, normalWord))
  io.result := Cat(0.U(32.W), res32)
}
