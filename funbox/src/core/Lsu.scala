package funbox.core

import chisel3._
import chisel3.util._
import funbox.isa._

/** Combinational LSU datapath inputs and outputs. */
class LsuIO extends Bundle {
  val baseData = Input(UInt(IsaConstants.Xlen.W))
  val rs2Data = Input(UInt(IsaConstants.Xlen.W))
  val offset = Input(UInt(Format.Load.Offset.width.W))
  val accessWidth = Input(UInt(Format.Load.Width.width.W))
  val ext = Input(Bool())
  val rdata = Input(UInt(IsaConstants.Xlen.W))

  val effAddr = Output(UInt(IsaConstants.Xlen.W))
  val storeData = Output(UInt(IsaConstants.Xlen.W))
  val loadRaw = Output(UInt(IsaConstants.Xlen.W))
  val loadData = Output(UInt(IsaConstants.Xlen.W))
}

/** Purely combinational load/store address generation and width formatting. */
class Lsu extends Module {
  val io = IO(new LsuIO)

  private val offsetBits = Format.Load.Offset.width
  private val sextOffset = Cat(
    Fill(IsaConstants.Xlen - offsetBits, io.offset(offsetBits - 1)),
    io.offset
  )
  io.effAddr := io.baseData + sextOffset

  private def maskByWidth(data: UInt, w: UInt): UInt = {
    MuxLookup(w, data)(
      Seq(
        AccessWidth.W8.U -> Cat(0.U(56.W), data(7, 0)),
        AccessWidth.W16.U -> Cat(0.U(48.W), data(15, 0)),
        AccessWidth.W32.U -> Cat(0.U(32.W), data(31, 0)),
        AccessWidth.W64.U -> data
      )
    )
  }

  private def extendLoad(raw: UInt, w: UInt, signExt: Bool): UInt = {
    val sextVal = MuxLookup(w, raw)(
      Seq(
        AccessWidth.W8.U -> Cat(Fill(56, raw(7)), raw(7, 0)),
        AccessWidth.W16.U -> Cat(Fill(48, raw(15)), raw(15, 0)),
        AccessWidth.W32.U -> Cat(Fill(32, raw(31)), raw(31, 0)),
        AccessWidth.W64.U -> raw
      )
    )
    Mux(signExt, sextVal, raw)
  }

  io.storeData := maskByWidth(io.rs2Data, io.accessWidth)
  io.loadRaw := maskByWidth(io.rdata, io.accessWidth)
  io.loadData := extendLoad(io.loadRaw, io.accessWidth, io.ext)
}
