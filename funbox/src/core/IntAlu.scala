package funbox.core

import chisel3._
import chisel3.util._
import funbox.isa._

/** Combinational integer ALU inputs and 64-bit result. */
class IntAluIO extends Bundle {
  val opType = Input(UInt(Format.RR.Type.width.W))
  val sat = Input(Bool())
  val isAddi = Input(Bool())
  val rs1Data = Input(UInt(IsaConstants.Xlen.W))
  val rs2Data = Input(UInt(IsaConstants.Xlen.W))
  val imm = Input(UInt(Format.RI.Imm.width.W))
  val result = Output(UInt(IsaConstants.Xlen.W))
}

/** 64/32/16/8-bit signed/unsigned wrapping or saturating integer adder.
  *
  * `opType(0)` selects signedness and `opType(2, 1)` selects lane width (`0..3`
  * -> `64..8`), matching `iss` semantics.
  */
class IntAlu extends Module {
  val io = IO(new IntAluIO)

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

  private val immExt = Mux(
    signed,
    Cat(Fill(32, io.imm(31)), io.imm),
    Cat(0.U(32.W), io.imm)
  )
  private val rhsWord = Mux(io.isAddi, immExt, io.rs2Data)

  // Single 64-bit adder: lower `w` bits of `rs1 + rhs` are independent of bits >= w.
  private val sum = io.rs1Data + rhsWord

  private def selectLaneSign(word: UInt): Bool = {
    MuxLookup(widthSel, word(laneWidths.head - 1))(
      indexedWidths.map { case (w, sel) => sel.U -> word(w - 1) }
    )
  }

  private val lhsSign = selectLaneSign(io.rs1Data)
  private val rhsSign = selectLaneSign(rhsWord)
  private val sumSign = selectLaneSign(sum)

  // Carry out of bit `w - 1` reconstructed from `(a, b, s)` at that bit position.
  private val uCarry =
    (lhsSign && rhsSign) || ((lhsSign || rhsSign) && !sumSign)
  private val sOverflow = (lhsSign === rhsSign) && (sumSign =/= lhsSign)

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
