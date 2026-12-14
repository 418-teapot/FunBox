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

/** Single-cycle retirement observation pulse emitted once per instruction. */
class RetireTrace extends Bundle {
  val valid = Bool()
  val pc = UInt(IsaConstants.PcWidth.W)
  val word = UInt(IsaConstants.InstrWidth.W)
  val wbValid = Bool()
  val wbAddr = UInt(IsaConstants.GprAddrWidth.W)
  val wbData = UInt(IsaConstants.Xlen.W)
}
