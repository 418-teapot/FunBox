package funbox.core.fpu

import chisel3._
import chisel3.util._
import funbox.isa._

/** Request bundle for the 4-stage pipelined floating-point unit. */
class FpuReq extends Bundle {
  val fpOp = FpOp()
  val fmtOH = UInt(FpFormatTable.numFormats.W)
  val rounding = UInt(Format.RR.Rounding.width.W)
  val sat = Bool()
  val rs1Data = UInt(IsaConstants.Xlen.W)
  val rs2Data = UInt(IsaConstants.Xlen.W)
}

/** Decoupled request and 3-cycle-later valid response for `Fpu`. */
class FpuIO extends Bundle {
  val req = Flipped(Decoupled(new FpuReq))
  val resp = Valid(UInt(IsaConstants.Xlen.W))
}

/** 4-stage pipelined floating-point unit backed by a unified `FpFma` core. */
class Fpu extends Module {
  val io = IO(new FpuIO)

  io.req.ready := true.B

  private val unpackA = Module(new FpUnpack)
  private val unpackC = Module(new FpUnpack)
  private val fma = Module(new FpFma)
  private val roundPack = Module(new FpRoundPack)

  unpackA.io.fmtOH := io.req.bits.fmtOH
  unpackA.io.raw := io.req.bits.rs1Data
  unpackC.io.fmtOH := io.req.bits.fmtOH
  unpackC.io.raw := io.req.bits.rs2Data

  private val bias8 = Mux1H(
    io.req.bits.fmtOH,
    FpFormatTable.specs.map(_.bias.U(8.W))
  )

  private val constOne = Wire(new FpInternal)
  constOne.sign := false.B
  constOne.rawExp := bias8
  constOne.expZero := false.B
  constOne.sig := (1 << 23).U(24.W)
  constOne.isZero := false.B
  constOne.isInf := false.B
  constOne.isNaN := false.B

  fma.io.valid := io.req.fire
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
