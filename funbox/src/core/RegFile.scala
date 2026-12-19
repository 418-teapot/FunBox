package funbox.core

import chisel3._
import chisel3.util._
import funbox.isa._

/** Dual-read, single-write GPR port (`rdata` valid one cycle after `ren`) plus
  * pred port.
  */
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

  val ready = Output(Bool())
}

/** Single 2R1W `SyncReadMem` GPR file plus predicate registers.
  *
  * FPGA backends replicate the read ports into BSRAM; ASIC synthesis maps the
  * single array to standard-cell registers without duplication. `r0` reads 0
  * and ignores writes; `pt` reads true and ignores writes.
  */
class RegFile extends Module {
  val io = IO(new RegFileIO)

  private val mem =
    SyncReadMem(IsaConstants.GprCount, UInt(IsaConstants.Xlen.W))

  // Scrub GPR entries 1..63 to zero after reset so unread entries read 0
  // while keeping the memory array reset-free for FPGA block RAM inference.
  private val clearing = RegInit(true.B)
  private val clearAddr = RegInit(1.U(IsaConstants.GprAddrWidth.W))

  io.ready := !clearing

  // Synchronous read-enable: `rdata` is valid on the cycle after `ren` is high.
  private val raw1 = mem.read(io.raddr1, io.ren)
  private val raw2 = mem.read(io.raddr2, io.ren)
  private val r1ZeroReg = RegEnable(io.raddr1 === 0.U, false.B, io.ren)
  private val r2ZeroReg = RegEnable(io.raddr2 === 0.U, false.B, io.ren)

  io.rdata1 := Mux(r1ZeroReg, 0.U, raw1)
  io.rdata2 := Mux(r2ZeroReg, 0.U, raw2)

  private val writeEn = clearing || (io.wen && io.waddr =/= 0.U)
  private val writeAddr = Mux(clearing, clearAddr, io.waddr)
  private val writeData = Mux(clearing, 0.U(IsaConstants.Xlen.W), io.wdata)

  when(writeEn) {
    mem.write(writeAddr, writeData)
  }

  when(clearing) {
    when(clearAddr === (IsaConstants.GprCount - 1).U) {
      clearing := false.B
    }.otherwise {
      clearAddr := clearAddr + 1.U
    }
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
