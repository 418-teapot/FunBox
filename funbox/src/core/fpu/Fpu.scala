package funbox.core.fpu

import chisel3._
import chisel3.util._
import funbox.isa._

/** Request bundle for the floating-point unit (`Add` 4-stage FMA / `Cmp`). */
class FpuReq extends Bundle {
  val fpOp = FpOp()
  val fmtOH = UInt(FpFormatTable.numFormats.W)
  val rounding = UInt(Format.RR.Rounding.width.W)
  val sat = Bool()
  val cond = UInt(Format.CmpRR.Cond.width.W)
  val rs1Data = UInt(IsaConstants.Xlen.W)
  val rs2Data = UInt(IsaConstants.Xlen.W)
}

/** Decoupled request, 3-cycle-later `Add` response, and combinational `Cmp`
  * result for `Fpu`.
  */
class FpuIO extends Bundle {
  val req = Flipped(Decoupled(new FpuReq))
  val resp = Valid(UInt(IsaConstants.Xlen.W))
  val cmpResult = Output(Bool())
}

/** 4-stage pipelined floating-point unit (`FpFma`) with combinational `FpCmp`.
  */
class Fpu extends Module {
  val io = IO(new FpuIO)

  io.req.ready := true.B

  private val unpackA = Module(new FpUnpack)
  private val unpackC = Module(new FpUnpack)
  private val cmp = Module(new FpCmp)
  private val fma = Module(new FpFma)
  private val roundPack = Module(new FpRoundPack)

  unpackA.io.fmtOH := io.req.bits.fmtOH
  unpackA.io.raw := io.req.bits.rs1Data
  unpackC.io.fmtOH := io.req.bits.fmtOH
  unpackC.io.raw := io.req.bits.rs2Data

  cmp.io.fmtOH := io.req.bits.fmtOH
  cmp.io.rawA := io.req.bits.rs1Data(30, 0)
  cmp.io.rawB := io.req.bits.rs2Data(30, 0)
  cmp.io.aSign := unpackA.io.out.sign
  cmp.io.aIsZero := unpackA.io.out.isZero
  cmp.io.aIsNaN := unpackA.io.out.isNaN
  cmp.io.bSign := unpackC.io.out.sign
  cmp.io.bIsZero := unpackC.io.out.isZero
  cmp.io.bIsNaN := unpackC.io.out.isNaN
  cmp.io.cond := io.req.bits.cond
  io.cmpResult := cmp.io.result

  private val bias8 =
    FpFormatTable.constByFmt(io.req.bits.fmtOH, 8)(s => BigInt(s.bias))

  private val constOne = Wire(new FpInternal)
  constOne.sign := false.B
  constOne.rawExp := bias8
  constOne.expZero := false.B
  constOne.sig := (1 << 23).U(24.W)
  constOne.isZero := false.B
  constOne.isInf := false.B
  constOne.isNaN := false.B

  fma.io.valid := io.req.fire && (io.req.bits.fpOp === FpOp.Add)
  fma.io.fmtOH := io.req.bits.fmtOH
  fma.io.rounding := io.req.bits.rounding
  fma.io.sat := io.req.bits.sat
  fma.io.a := unpackA.io.out
  fma.io.b := constOne
  fma.io.c := unpackC.io.out

  roundPack.io.in := fma.io.out

  io.resp.valid := fma.io.outValid
  io.resp.bits := roundPack.io.result
}
