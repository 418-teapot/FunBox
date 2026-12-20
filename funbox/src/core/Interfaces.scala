package funbox.core

import chisel3._
import chisel3.util._
import funbox.isa._

/** Word-aligned instruction fetch address request. */
class ImemReq extends Bundle {
  val addr = UInt(IsaConstants.PcWidth.W)
}

/** Instruction memory port; `resp.valid` arrives 1 cycle after `req.fire`. */
class ImemPort extends Bundle {
  val req = Decoupled(new ImemReq)
  val resp = Flipped(Valid(UInt(IsaConstants.InstrWidth.W)))
}

/** Data memory request carrying address, access width, cache policy, and write
  * data.
  */
class DmemReq extends Bundle {
  val isWrite = Bool()
  val space = UInt(Format.Load.Space.width.W)
  val addr = UInt(IsaConstants.Xlen.W)
  val accessWidth = UInt(Format.Load.Width.width.W)
  val cache = UInt(Format.Load.Cache.width.W)
  val wdata = UInt(IsaConstants.Xlen.W)
}

/** Data memory read response; carries 64-bit little-endian raw unsigned data.
  */
class DmemResp extends Bundle {
  val rdata = UInt(IsaConstants.Xlen.W)
}

/** Data memory port; `resp.valid` arrives after `req.fire` for loads and
  * stores.
  */
class DmemPort extends Bundle {
  val req = Decoupled(new DmemReq)
  val resp = Flipped(Valid(new DmemResp))
}

/** Single-cycle retirement observation pulse emitted once per instruction. */
class RetireTrace extends Bundle {
  val valid = Bool()
  val pc = UInt(IsaConstants.PcWidth.W)
  val word = UInt(IsaConstants.InstrWidth.W)
  val wbValid = Bool()
  val wbAddr = UInt(IsaConstants.GprAddrWidth.W)
  val wbData = UInt(IsaConstants.Xlen.W)
  val predWbValid = Bool()
  val predWbAddr = UInt(IsaConstants.PredAddrWidth.W)
  val predWbData = Bool()
  val memValid = Bool()
  val memIsWrite = Bool()
  val memSpace = UInt(Format.Load.Space.width.W)
  val memAddr = UInt(IsaConstants.Xlen.W)
  val memWidth = UInt(Format.Load.Width.width.W)
  val memValue = UInt(IsaConstants.Xlen.W)
  val memCache = UInt(Format.Load.Cache.width.W)
  val halted = Bool()
}
