package funbox.core

import chisel3._
import chisel3.util._
import funbox.isa._

/** Dual-read, single-write GPR port (`ren` holds raddr) plus pred port. */
class RegFileIO extends Bundle {
  val raddr1 = Input(UInt(IsaConstants.GprAddrWidth.W))
  val raddr2 = Input(UInt(IsaConstants.GprAddrWidth.W))
  val ren = Input(Bool())
  val rdata1 = Output(UInt(IsaConstants.Xlen.W))
  val rdata2 = Output(UInt(IsaConstants.Xlen.W))

  val wen = Input(Bool())
  val waddr = Input(UInt(IsaConstants.GprAddrWidth.W))
  val wdata = Input(UInt(IsaConstants.Xlen.W))

  val predRaddr = Input(UInt(IsaConstants.PredAddrWidth.W))
  val predRdata = Output(Bool())
  val predWen = Input(Bool())
  val predWaddr = Input(UInt(IsaConstants.PredAddrWidth.W))
  val predWdata = Input(Bool())
}

/** Mirrored dual-`SyncReadMem` GPR file for block RAM inference.
  *
  * `r0` reads 0 and ignores writes; `pt` reads true and ignores writes.
  */
class RegFile extends Module {
  val io = IO(new RegFileIO)

  // Two mirrored 1R1W memories let two simultaneous reads infer block RAM.

  private val mem1 =
    SyncReadMem(IsaConstants.GprCount, UInt(IsaConstants.Xlen.W))
  private val mem2 =
    SyncReadMem(IsaConstants.GprCount, UInt(IsaConstants.Xlen.W))
  // Track which GPRs have been written since reset so unread entries return 0.
  private val validMask = RegInit(0.U(IsaConstants.GprCount.W))

  // Hold previous read address when `ren` is low so `rdata` stays stable.
  private val raddr1Reg = RegEnable(io.raddr1, 0.U, io.ren)
  private val raddr2Reg = RegEnable(io.raddr2, 0.U, io.ren)
  private val effRaddr1 = Mux(io.ren, io.raddr1, raddr1Reg)
  private val effRaddr2 = Mux(io.ren, io.raddr2, raddr2Reg)

  private val raw1 = mem1.read(effRaddr1)
  private val raw2 = mem2.read(effRaddr2)
  private val r1ZeroReg =
    RegEnable(io.raddr1 === 0.U || !validMask(io.raddr1), false.B, io.ren)
  private val r2ZeroReg =
    RegEnable(io.raddr2 === 0.U || !validMask(io.raddr2), false.B, io.ren)

  io.rdata1 := Mux(r1ZeroReg, 0.U, raw1)
  io.rdata2 := Mux(r2ZeroReg, 0.U, raw2)

  when(io.wen && io.waddr =/= 0.U) {
    mem1.write(io.waddr, io.wdata)
    mem2.write(io.waddr, io.wdata)
    validMask := validMask | (1.U << io.waddr)
  }

  private val preds = RegInit(
    VecInit(Seq.fill(IsaConstants.PredCount)(false.B))
  )
  when(io.predWen && io.predWaddr =/= IsaConstants.PredTrue.U) {
    preds(io.predWaddr) := io.predWdata
  }
  io.predRdata := Mux(
    io.predRaddr === IsaConstants.PredTrue.U,
    true.B,
    preds(io.predRaddr)
  )
}
