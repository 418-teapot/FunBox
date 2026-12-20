package funbox.core

import chisel3._
import chisel3.util._
import funbox.isa._

/** Combinational integer ALU inputs, 64-bit add result, and comparison flag. */
class AluIO extends Bundle {
  val opType = Input(UInt(Format.RR.Type.width.W))
  val sat = Input(Bool())
  val isCmp = Input(Bool())
  val cond = Input(UInt(Format.CmpRR.Cond.width.W))
  val rs1Data = Input(UInt(IsaConstants.Xlen.W))
  val rs2Data = Input(UInt(IsaConstants.Xlen.W))
  val result = Output(UInt(IsaConstants.Xlen.W))
  val cmpResult = Output(Bool())
}

/** 64/32/16/8-bit signed/unsigned wrapping/saturating integer adder and
  * comparator sharing a single 64-bit adder.
  *
  * `opType(0)` selects signedness and `opType(2, 1)` selects lane width (`0..3`
  * -> `64..8`), matching `iss` semantics.
  */
class Alu extends Module {
  val io = IO(new AluIO)

  private val signed = io.opType(0)
  private val widthSel = io.opType(2, 1)

  private val laneWidths = Seq(64, 32, 16, 8)
  require(
    laneWidths.head == IsaConstants.Xlen,
    "widest lane must equal IsaConstants.Xlen"
  )
  require(
    laneWidths.length <= (1 << widthSel.getWidth),
    "laneWidths count must fit in widthSel"
  )
  require(
    laneWidths.zip(laneWidths.tail).forall { case (hi, lo) => hi > lo },
    "laneWidths must be strictly descending to match widthSel encoding"
  )
  private val indexedWidths = laneWidths.zipWithIndex
  private val ascWidths = indexedWidths.reverse

  // Single 64-bit adder via carry-in slot concatenation: lower `w` bits of
  // `rs1 + rhsEff + isCmp` are independent of bits >= w.
  private val rhsEff = Mux(io.isCmp, ~io.rs2Data, io.rs2Data)
  private val sum =
    (Cat(io.rs1Data, 1.U(1.W)) + Cat(rhsEff, io.isCmp))(IsaConstants.Xlen, 1)

  private val maxWidth = laneWidths.head
  private val minSel = laneWidths.length - 1

  private def selectLaneSign(word: UInt): Bool = {
    MuxLookup(widthSel, word(maxWidth - 1))(
      indexedWidths.map { case (w, sel) => sel.U -> word(w - 1) }
    )
  }

  private val lhsSign = selectLaneSign(io.rs1Data)
  private val rhsSign = selectLaneSign(rhsEff)
  private val sumSign = selectLaneSign(sum)

  // Precompute carry/overflow/clamp/sign-extension/comparison controls for both
  // `sumSign = 0` and `sumSign = 1` in parallel with the 64-bit carry chain.
  private val uCarry0 = lhsSign || rhsSign
  private val uCarry1 = lhsSign && rhsSign
  private val sOverflow0 = lhsSign && rhsSign
  private val sOverflow1 = !lhsSign && !rhsSign

  private val clampEn0 = io.sat && Mux(signed, sOverflow0, uCarry0)
  private val clampEn1 = io.sat && Mux(signed, sOverflow1, uCarry1)
  private val extBit0 = signed && clampEn0 && lhsSign
  private val extBit1 = signed && (!clampEn1 || lhsSign)

  // Independent equality tree so `isE` does not sit behind the 64-bit carry chain.
  private val diff = io.rs1Data ^ io.rs2Data
  private val eqByWidth = ascWidths
    .scanLeft((0, true.B)) { case ((prevW, accEq), (w, _)) =>
      (w, accEq && (diff(w - 1, prevW) === 0.U))
    }
    .tail
    .zip(ascWidths)
    .map { case ((_, eq), (_, sel)) => sel.U -> eq }
  private val isE = MuxLookup(widthSel, eqByWidth.last._2)(eqByWidth)
  private val isL0 = Mux(signed, sOverflow0, !uCarry0)
  private val isL1 = Mux(signed, !sOverflow1, !uCarry1)
  private val isL = Mux(sumSign, isL1, isL0)
  private val isG = !isE && !isL
  io.cmpResult := (io.cond(2, 0) & Cat(isL, isG, isE)).orR

  private val bodyClampVal = !signed || !lhsSign
  private val msbClampVal = !signed || lhsSign

  private val prevWidths = 0 +: ascWidths.init.map(_._1)
  private val segments =
    prevWidths.zip(ascWidths).map { case (prev, (w, sel)) =>
      val outside = if (sel == minSel) false.B else widthSel > sel.U
      val msbClamp =
        if (w == maxWidth) msbClampVal
        else Mux(widthSel === sel.U, msbClampVal, bodyClampVal)
      val bodyWidth = w - 1 - prev

      def resolveCandidate(clampEnC: Bool, extBitC: Bool): UInt = {
        val overrideEn = outside || clampEnC
        val msbFill = Mux(outside, extBitC, msbClamp)
        val msbBit = Mux(overrideEn, msbFill, sum(w - 1))
        if (bodyWidth > 0) {
          val bodyFill = Mux(outside, extBitC, bodyClampVal)
          val bodyBits =
            Mux(overrideEn, Fill(bodyWidth, bodyFill), sum(w - 2, prev))
          Cat(msbBit, bodyBits)
        } else {
          msbBit
        }
      }

      Mux(
        sumSign,
        resolveCandidate(clampEn1, extBit1),
        resolveCandidate(clampEn0, extBit0)
      )
    }

  io.result := Cat(segments.reverse)
}
