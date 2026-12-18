package funbox.core.fpu

import chisel3._
import chisel3.util._
import funbox.isa._

/** Stage 1 -> Stage 2 payload produced by `FpFmaAlign`. */
class FpFmaAligned extends Bundle {
  val fmtOH = UInt(FpFormatTable.numFormats.W)
  val rounding = UInt(Format.RR.Rounding.width.W)
  val sat = Bool()
  val pSign = Bool()
  val cSign = Bool()
  val pIsZero = Bool()
  val effSub = Bool()
  val resIsNaN = Bool()
  val resIsInf = Bool()
  val infSign = Bool()
  val bothZero = Bool()
  val zeroSign = Bool()
  val topExp = SInt(11.W)
  val pExt = UInt(77.W)
  val cFine55 = UInt(55.W)
  val cSig = UInt(24.W)
  val cCoarseShift = UInt(2.W)
  val cAbovePNoZero = Bool()
  val shiftGe76 = Bool()
  val cSticky = Bool()
}

/** Stage 2 -> Stage 3 payload produced by `FpFmaAddLza`. */
class FpFmaAddLzaOut extends Bundle {
  val fmtOH = UInt(FpFormatTable.numFormats.W)
  val rounding = UInt(Format.RR.Rounding.width.W)
  val sat = Bool()
  val resIsNaN = Bool()
  val resIsInf = Bool()
  val infSign = Bool()
  val bothZero = Bool()
  val zeroSign = Bool()
  val cancelledZero = Bool()
  val resSign = Bool()
  val topExp = SInt(11.W)
  val mag77 = UInt(77.W)
  val lzaShift = UInt(7.W)
  val canCorr = Bool()
}

/** Stage 3 -> Stage 4 payload carrying normalized unrounded result and flags.
  */
class FpFmaResult extends Bundle {
  val fmtOH = UInt(FpFormatTable.numFormats.W)
  val rounding = UInt(Format.RR.Rounding.width.W)
  val sat = Bool()
  val sign = Bool()
  val exp = SInt(11.W)
  val sig24 = UInt(24.W)
  val lsb = Bool()
  val guard = Bool()
  val sticky = Bool()
  val fracAllOnes = Bool()
  val fracMaxMinusOne = Bool()
  val isZero = Bool()
  val isInf = Bool()
  val isNaN = Bool()
}

/** Stage 1 ports for special-case arbitration, multiplication, and alignment.
  */
class FpFmaAlignIO extends Bundle {
  val fmtOH = Input(UInt(FpFormatTable.numFormats.W))
  val rounding = Input(UInt(Format.RR.Rounding.width.W))
  val sat = Input(Bool())
  val a = Input(new FpInternal)
  val b = Input(new FpInternal)
  val c = Input(new FpInternal)
  val out = Output(new FpFmaAligned)
}

/** Combinational Stage 1: special-case resolution, 24x24 product, fine
  * alignment shift (0..31 bits), and parallel sticky precomputation.
  */
class FpFmaAlign extends Module {
  val io = IO(new FpFmaAlignIO)

  private val pSign = io.a.sign ^ io.b.sign
  private val pIsZero = io.a.isZero || io.b.isZero
  private val pIsInf = !pIsZero && (io.a.isInf || io.b.isInf)
  private val pInvalid =
    (io.a.isZero && io.b.isInf) || (io.a.isInf && io.b.isZero)

  private val resIsNaN =
    io.a.isNaN || io.b.isNaN || io.c.isNaN || pInvalid ||
      (pIsInf && io.c.isInf && (pSign =/= io.c.sign))
  private val resIsInf = !resIsNaN && (pIsInf || io.c.isInf)
  private val infSign = Mux(pIsInf, pSign, io.c.sign)
  private val bothZero = !resIsNaN && !resIsInf && pIsZero && io.c.isZero
  private val zeroSign =
    Mux(pSign === io.c.sign, pSign, io.rounding === RoundingMode.Rdn.U)

  private val prod48 = Mux(pIsZero, 0.U(48.W), io.a.sig * io.b.sig)

  private def csa32(u: UInt, v: UInt, w: UInt): (UInt, UInt) = {
    val s = u ^ v ^ w
    val c = Cat(((u & v) | (u & w) | (v & w))(9, 0), 0.U(1.W))
    (s, c)
  }
  private val minRawExp =
    FpFormatTable.constByFmt(io.fmtOH, 11)(s => BigInt(s.minRawExp)).asSInt
  private val k27MinusBias =
    FpFormatTable.constByFmt(io.fmtOH, 11)(s => BigInt(27 - s.bias))
  private val aRawU = Cat(0.U(3.W), io.a.rawExp)
  private val bRawU = Cat(0.U(3.W), io.b.rawExp)
  private val cRawU = Cat(0.U(3.W), io.c.rawExp)
  private val cRawNot = ~cRawU
  private val cEffExp =
    Cat(0.U(3.W), io.c.rawExp(7, 1), io.c.rawExp(0) || io.c.expZero).asSInt

  private val (pS, pCRaw) = csa32(aRawU, bRawU, k27MinusBias)
  private val pC = Cat(pCRaw(10, 1), io.a.expZero)
  private val pTopRaw =
    (Cat(pS, 1.U(1.W)) + Cat(pC, io.b.expZero))(11, 1).asSInt

  private val (dS1, dC1Raw) = csa32(aRawU, bRawU, cRawNot)
  private val dC1 = Cat(dC1Raw(10, 1), io.b.expZero)
  private val (dS2, dC2Raw) = csa32(dS1, dC1, k27MinusBias)
  private val dC2 = Cat(dC2Raw(10, 1), io.a.expZero)
  private val rawDiff =
    (Cat(dS2, 1.U(1.W)) + Cat(dC2, !io.c.expZero))(11, 1).asSInt

  private val cGtP = rawDiff(10)
  private val pUnderflows = pIsZero || (pTopRaw < minRawExp)
  private val cAbovePNoZero = pUnderflows || cGtP
  private val cAboveP = !io.c.isZero && cAbovePNoZero
  private val topExp =
    Mux(cAboveP, cEffExp, Mux(pUnderflows, minRawExp, pTopRaw))

  // Align `c.sig` in the 76-bit fixed-anchor window (`c.sig` starts at [75:52]
  // with 52 trailing zeros). Fine right-shift (0..31 bits) leaves [20:0] zero
  // and drops no bits; coarse shift (32/64 bits) and final alignment selection
  // run at the start of Stage 2.
  private val alignWindowBits = 76
  private val cPreZeroPad = 52
  private val fineShiftMax = 31
  private val stickyMinShift = cPreZeroPad + 1
  private val stickyTableEntries = alignWindowBits - stickyMinShift

  private val shiftAmt = rawDiff.asUInt(6, 0)
  private val cFinePre = Cat(io.c.sig, 0.U(fineShiftMax.W))
  private val cFine55 = (0 until 5).foldLeft(cFinePre) { case (cur, stage) =>
    val amt = 1 << stage
    Mux(shiftAmt(stage), Cat(0.U(amt.W), cur(54, amt)), cur)
  }

  // `c.sig(k)` shifts out of the 76-bit window once `rawDiff >= 53 + k`.
  // Precomputing the 23-bit prefix-OR of `c.sig` in parallel with `rawDiff`
  // delivers `cSticky` directly from `s1Reg` to Stage 2's adder bit 0.
  private val sigOrPrefix = VecInit(
    (0 until stickyTableEntries).map(k => io.c.sig(k, 0).orR) ++
      Seq.fill(32 - stickyTableEntries)(false.B)
  )
  private val shiftGeSticky = rawDiff >= stickyMinShift.S(11.W)
  private val shiftGe76 = rawDiff >= alignWindowBits.S(11.W)
  private val stickyIdx = (rawDiff - stickyMinShift.S(11.W))(4, 0)
  private val cLostSticky = Mux(shiftGeSticky, sigOrPrefix(stickyIdx), false.B)
  private val cSticky = !cAboveP && Mux(shiftGe76, !io.c.isZero, cLostSticky)
  private val prodWin =
    Mux(pUnderflows || cAboveP, 0.U(76.W), Cat(0.U(26.W), prod48, 0.U(2.W)))
  private val pSticky = (pUnderflows || cAboveP) && !pIsZero

  io.out.fmtOH := io.fmtOH
  io.out.rounding := io.rounding
  io.out.sat := io.sat
  io.out.pSign := pSign
  io.out.cSign := io.c.sign
  io.out.pIsZero := pIsZero
  io.out.effSub := (pSign =/= io.c.sign) && !pIsZero && !io.c.isZero
  io.out.resIsNaN := resIsNaN
  io.out.resIsInf := resIsInf
  io.out.infSign := infSign
  io.out.bothZero := bothZero
  io.out.zeroSign := zeroSign
  io.out.topExp := topExp
  io.out.pExt := Cat(prodWin, pSticky)
  io.out.cFine55 := cFine55
  io.out.cSig := io.c.sig
  io.out.cCoarseShift := shiftAmt(6, 5)
  io.out.cAbovePNoZero := cAbovePNoZero
  io.out.shiftGe76 := shiftGe76
  io.out.cSticky := cSticky
}

/** Stage 2 ports for 77-bit effective add/sub and parallel LZA. */
class FpFmaAddLzaIO extends Bundle {
  val in = Input(new FpFmaAligned)
  val out = Output(new FpFmaAddLzaOut)
}

/** Combinational Stage 2: coarse alignment shift (32/64 bits), final alignment
  * selection, and 77-bit effective add/sub in parallel with bidirectional
  * Schmookler-Nowka LZA and single logarithmic tree CLZ.
  */
class FpFmaAddLza extends Module {
  val io = IO(new FpFmaAddLzaIO)

  private val pExt = io.in.pExt
  private val cAfterFine = Cat(io.in.cFine55, 0.U(21.W))
  private val cAfter32 = Mux(
    io.in.cCoarseShift(0),
    Cat(0.U(32.W), cAfterFine(75, 32)),
    cAfterFine
  )
  private val cShifted = Mux(
    io.in.cCoarseShift(1),
    Cat(0.U(64.W), cAfter32(75, 64)),
    cAfter32
  )
  private val cPre = Cat(io.in.cSig, 0.U(52.W))
  private val cAligned =
    Mux(io.in.cAbovePNoZero, cPre, Mux(io.in.shiftGe76, 0.U(76.W), cShifted))
  private val cExt = Cat(cAligned, io.in.cSticky)
  private val effSub = io.in.effSub

  private val cOp = Mux(effSub, ~cExt, cExt)
  private val mainSum78 =
    (Cat(0.U(1.W), pExt, 1.U(1.W)) + Cat(effSub, cOp, effSub))(78, 1)
  private val cGreater = mainSum78(77)
  private val subRev77 = cExt - pExt

  private val mag77 = Mux(effSub && cGreater, subRev77, mainSum78(76, 0))
  private val addSign = Mux(io.in.pIsZero, io.in.cSign, io.in.pSign)
  private val subSign = Mux(cGreater, io.in.cSign, io.in.pSign)
  private val resSign = Mux(effSub, subSign, addSign)
  private val specialOrZero =
    io.in.resIsNaN || io.in.resIsInf || io.in.bothZero

  // Bidirectional 3-bit window LZA; `eVec` also checks exact cancellation.
  private val eVec = ~(pExt ^ cExt)
  private val cancelledZero = !specialOrZero && effSub && eVec.andR

  private def eAt(idx: Int): Bool =
    if (idx < 0 || idx >= 77) true.B else eVec(idx)
  private def gAt(idx: Int): Bool =
    if (idx < 0 || idx >= 77) false.B else pExt(idx) && !cExt(idx)
  private def lAt(idx: Int): Bool =
    if (idx < 0 || idx >= 77) false.B else !pExt(idx) && cExt(idx)

  private val fSubBits = (0 until 77).map { i =>
    Mux(
      eAt(i + 1),
      (gAt(i) && !lAt(i - 1)) || (lAt(i) && !gAt(i - 1)),
      (lAt(i) && !lAt(i - 1)) || (gAt(i) && !gAt(i - 1)) || eAt(i)
    )
  }
  private val fSub = VecInit(fSubBits).asUInt
  private val aOrB = pExt | cExt
  private val aOrBShift = Cat(aOrB(76) || aOrB(75), aOrB(74, 0), 0.U(1.W))

  private def treeClzPow2(x: UInt): (Bool, UInt) = {
    val w = x.getWidth
    if (w == 2) {
      (!x(1) && !x(0), (!x(1)).asUInt)
    } else {
      val half = w / 2
      val (hiZero, hiCnt) = treeClzPow2(x(w - 1, half))
      val (loZero, loCnt) = treeClzPow2(x(half - 1, 0))
      (hiZero && loZero, Cat(hiZero, Mux(hiZero, loCnt, hiCnt)))
    }
  }

  private def treeClz77(v: UInt): UInt = {
    val padded = Cat(v, 0.U(51.W))
    val (allZero, cnt) = treeClzPow2(padded)
    Mux(allZero, 76.U(7.W), cnt)
  }

  private val rawLzaShift = treeClz77(Mux(effSub, fSub, aOrBShift))

  private val minRawExp =
    FpFormatTable.constByFmt(io.in.fmtOH, 11)(s => BigInt(s.minRawExp)).asSInt
  private val maxLeftShift = (io.in.topExp - minRawExp).asUInt(8, 0)
  private val lzaShift9 = Cat(0.U(2.W), rawLzaShift)
  private val shiftClamped = lzaShift9 >= maxLeftShift
  private val clampedShift = Mux(shiftClamped, maxLeftShift(6, 0), rawLzaShift)
  private val canCorr = lzaShift9 < maxLeftShift

  io.out.fmtOH := io.in.fmtOH
  io.out.rounding := io.in.rounding
  io.out.sat := io.in.sat
  io.out.resIsNaN := io.in.resIsNaN
  io.out.resIsInf := io.in.resIsInf
  io.out.infSign := io.in.infSign
  io.out.bothZero := io.in.bothZero
  io.out.zeroSign := io.in.zeroSign
  io.out.cancelledZero := cancelledZero
  io.out.resSign := resSign
  io.out.topExp := io.in.topExp
  io.out.mag77 := mag77
  io.out.lzaShift := clampedShift
  io.out.canCorr := canCorr
}

/** Stage 3 ports for barrel normalization and 1-bit LZA correction. */
class FpFmaNormIO extends Bundle {
  val in = Input(new FpFmaAddLzaOut)
  val out = Output(new FpFmaResult)
}

/** Combinational Stage 3: 7-stage logarithmic left-shift, 1-bit LZA error
  * correction, exponent update, 24-bit significand, and per-format rounding
  * flag extraction.
  */
class FpFmaNorm extends Module {
  val io = IO(new FpFmaNormIO)

  private val preNorm77 = (0 until 7).foldLeft(io.in.mag77) {
    case (cur, stage) =>
      val amt = 1 << stage
      Mux(io.in.lzaShift(stage), Cat(cur(76 - amt, 0), 0.U(amt.W)), cur)
  }

  private val shiftS11 = Cat(0.U(4.W), io.in.lzaShift).asSInt
  private val expNoCorr = io.in.topExp - shiftS11
  private val expWithCorr = io.in.topExp + (~shiftS11.asUInt).asSInt

  private val needCorr = !preNorm77(76) && io.in.canCorr
  private val resExp = Mux(needCorr, expWithCorr, expNoCorr)
  private val top26 = Mux(needCorr, preNorm77(75, 50), preNorm77(76, 51))
  private val low50Or = preNorm77(49, 0).orR
  private val sticky = low50Or || (!needCorr && preNorm77(50))

  private val extSig = Cat(top26, sticky)
  private val lsb = FpFormatTable.mux1HGrouped(io.in.fmtOH)(_.fracBits)(s =>
    extSig(26 - s.fracBits)
  )
  private val guard = FpFormatTable.mux1HGrouped(io.in.fmtOH)(_.fracBits)(s =>
    extSig(25 - s.fracBits)
  )
  private val roundSticky =
    FpFormatTable.mux1HGrouped(io.in.fmtOH)(_.fracBits)(s =>
      extSig(24 - s.fracBits, 0) =/= 0.U
    )
  private val fracAllOnes =
    FpFormatTable.mux1HGrouped(io.in.fmtOH)(_.fracBits) { s =>
      if (s.fracBits > 0) extSig(25, 26 - s.fracBits).andR else true.B
    }
  private val fracMaxMinusOne =
    FpFormatTable.mux1HGroupedOpt(io.in.fmtOH, false.B)(s =>
      if (s.maxExpFracAllOnesIsNaN) Some(s.fracBits) else None
    )(s => extSig(25, 26 - s.fracBits) === (s.fracMask - 1).U(s.fracBits.W))

  private val rdnMode = io.in.rounding === RoundingMode.Rdn.U
  private val finOrCancelSign = Mux(io.in.cancelledZero, rdnMode, io.in.resSign)

  io.out.fmtOH := io.in.fmtOH
  io.out.rounding := io.in.rounding
  io.out.sat := io.in.sat
  io.out.sign := Mux(
    io.in.resIsInf,
    io.in.infSign,
    Mux(io.in.bothZero, io.in.zeroSign, finOrCancelSign)
  )
  io.out.exp := resExp
  io.out.sig24 := extSig(26, 3)
  io.out.lsb := lsb
  io.out.guard := guard
  io.out.sticky := roundSticky
  io.out.fracAllOnes := fracAllOnes
  io.out.fracMaxMinusOne := fracMaxMinusOne
  io.out.isZero := io.in.bothZero || io.in.cancelledZero
  io.out.isInf := io.in.resIsInf
  io.out.isNaN := io.in.resIsNaN
}

/** 3-stage pipelined unified FMA core (`A * B + C`, producing unrounded
  * `FpFmaResult` 3 cycles after `io.valid` for Stage 4 `FpRoundPack`).
  */
class FpFmaIO extends Bundle {
  val valid = Input(Bool())
  val fmtOH = Input(UInt(FpFormatTable.numFormats.W))
  val rounding = Input(UInt(Format.RR.Rounding.width.W))
  val sat = Input(Bool())
  val a = Input(new FpInternal)
  val b = Input(new FpInternal)
  val c = Input(new FpInternal)
  val outValid = Output(Bool())
  val out = Output(new FpFmaResult)
}

/** 3-stage pipelined ASIC-style FMA core (`FpFmaAlign -> s1Reg -> FpFmaAddLza
  * -> s2Reg -> FpFmaNorm -> s3Reg`).
  */
class FpFma extends Module {
  val io = IO(new FpFmaIO)

  private val align = Module(new FpFmaAlign)
  private val addLza = Module(new FpFmaAddLza)
  private val norm = Module(new FpFmaNorm)

  align.io.fmtOH := io.fmtOH
  align.io.rounding := io.rounding
  align.io.sat := io.sat
  align.io.a := io.a
  align.io.b := io.b
  align.io.c := io.c

  private val s1Valid = RegNext(io.valid, false.B)
  private val s1Reg = RegEnable(align.io.out, io.valid)

  addLza.io.in := s1Reg

  private val s2Valid = RegNext(s1Valid, false.B)
  private val s2Reg = RegEnable(addLza.io.out, s1Valid)

  norm.io.in := s2Reg

  private val s3Valid = RegNext(s2Valid, false.B)
  private val s3Reg = RegEnable(norm.io.out, s2Valid)

  io.outValid := s3Valid
  io.out := s3Reg
}
