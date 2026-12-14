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

  private val immExt = Mux(
    signed,
    Cat(Fill(32, io.imm(31)), io.imm),
    Cat(0.U(32.W), io.imm)
  )
  private val rhsWord = Mux(io.isAddi, immExt, io.rs2Data)

  private def computeWidth(w: Int): UInt = {
    val lhs = io.rs1Data(w - 1, 0)
    val rhs = rhsWord(w - 1, 0)
    val sumExt = lhs +& rhs
    val wrap = sumExt(w - 1, 0)

    val uSat = ((BigInt(1) << w) - 1).U(w.W)
    val uRes = Mux(io.sat && sumExt(w), uSat, wrap)

    val lhsSign = lhs(w - 1)
    val rhsSign = rhs(w - 1)
    val sumSign = wrap(w - 1)
    val sOverflow = (lhsSign === rhsSign) && (sumSign =/= lhsSign)
    val sMax = ((BigInt(1) << (w - 1)) - 1).U(w.W)
    val sMin = (BigInt(1) << (w - 1)).U(w.W)
    val sClamp = Mux(lhsSign, sMin, sMax)
    val sRes = Mux(io.sat && sOverflow, sClamp, wrap)

    val laneRes = Mux(signed, sRes, uRes)
    if (w == IsaConstants.Xlen) {
      laneRes
    } else {
      val padBits = IsaConstants.Xlen - w
      Mux(
        signed,
        Cat(Fill(padBits, laneRes(w - 1)), laneRes),
        Cat(0.U(padBits.W), laneRes)
      )
    }
  }

  io.result := MuxLookup(widthSel, 0.U(IsaConstants.Xlen.W))(
    Seq(
      0.U -> computeWidth(64),
      1.U -> computeWidth(32),
      2.U -> computeWidth(16),
      3.U -> computeWidth(8)
    )
  )
}
