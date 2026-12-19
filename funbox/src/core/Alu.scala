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

  // Single 64-bit adder: lower `w` bits of `rs1 + rhsEff + isCmp` are independent of bits >= w.
  private val rhsEff = Mux(io.isCmp, ~io.rs2Data, io.rs2Data)
  private val sum = io.rs1Data + rhsEff + io.isCmp

  private def selectLaneSign(word: UInt): Bool = {
    MuxLookup(widthSel, word(laneWidths.head - 1))(
      indexedWidths.map { case (w, sel) => sel.U -> word(w - 1) }
    )
  }

  private val lhsSign = selectLaneSign(io.rs1Data)
  private val rhsSign = selectLaneSign(rhsEff)
  private val sumSign = selectLaneSign(sum)

  // Carry out of bit `w - 1` reconstructed from `(a, b, s)` at that bit position.
  private val uCarry =
    (lhsSign && rhsSign) || ((lhsSign || rhsSign) && !sumSign)
  private val sOverflow = (lhsSign === rhsSign) && (sumSign =/= lhsSign)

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
  private val isL = Mux(signed, sumSign ^ sOverflow, !uCarry)
  private val isG = !isE && !isL
  io.cmpResult := (io.cond(2, 0) & Cat(isL, isG, isE)).orR

  private val clampEn = io.sat && Mux(signed, sOverflow, uCarry)
  private val bodyClampVal = !signed || !lhsSign
  private val msbClampVal = !signed || lhsSign
  private val extBit = signed && Mux(clampEn, lhsSign, sumSign)

  private val maxWidth = laneWidths.head
  private val minSel = laneWidths.length - 1
  private val prevWidths = 0 +: ascWidths.init.map(_._1)
  private val segments =
    prevWidths.zip(ascWidths).map { case (prev, (w, sel)) =>
      val outside = if (sel == minSel) false.B else widthSel > sel.U
      val overrideEn = outside || clampEn

      val msbClamp =
        if (w == maxWidth) msbClampVal
        else Mux(widthSel === sel.U, msbClampVal, bodyClampVal)
      val msbBit = Mux(overrideEn, Mux(outside, extBit, msbClamp), sum(w - 1))

      val bodyWidth = w - 1 - prev
      if (bodyWidth > 0) {
        val bodyVal = Mux(outside, extBit, bodyClampVal)
        val bodyBits =
          Mux(overrideEn, Fill(bodyWidth, bodyVal), sum(w - 2, prev))
        Cat(msbBit, bodyBits)
      } else {
        msbBit
      }
    }

  io.result := Cat(segments.reverse)
}
