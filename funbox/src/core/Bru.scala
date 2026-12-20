package funbox.core

import chisel3._
import chisel3.util._
import funbox.isa._

/** Combinational branch/control-flow unit inputs and outputs. */
class BruIO extends Bundle {
  val pc = Input(UInt(IsaConstants.PcWidth.W))
  val offset = Input(UInt(Format.Br.Offset.width.W))
  val isBranch = Input(Bool())
  val predTaken = Input(Bool())
  val isExit = Input(Bool())

  val nextPc = Output(UInt(IsaConstants.PcWidth.W))
  val halted = Output(Bool())
}

/** Purely combinational next-PC and halt unit sharing one 61-bit adder for
  * sequential (`pc + 8`) and PC-relative branch (`pc + (sext(offset) << 3)`)
  * targets.
  */
class Bru extends Module {
  require(
    IsaConstants.PcWidth == 64 &&
      Format.Br.Offset.width == 24 &&
      IsaConstants.InstrBytes == 8
  )

  val io = IO(new BruIO)

  private val instrShift = 3
  private val wordWidth = IsaConstants.PcWidth - instrShift
  private val offsetBits = Format.Br.Offset.width
  private val takeBranch = io.isBranch && io.predTaken

  private val sextInstrOffset = Cat(
    Fill(wordWidth - offsetBits, io.offset(offsetBits - 1)),
    io.offset
  )
  private val stepWords = Mux(takeBranch, sextInstrOffset, 1.U(wordWidth.W))
  private val nextWordPc =
    io.pc(IsaConstants.PcWidth - 1, instrShift) + stepWords
  private val computedPc = Cat(nextWordPc, io.pc(instrShift - 1, 0))

  io.nextPc := Mux(io.isExit, io.pc, computedPc)
  io.halted := io.isExit
}
