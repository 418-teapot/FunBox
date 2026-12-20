package funbox.core.fpu

import chisel3._
import chisel3.util.Cat
import funbox.isa._

/** Combinational floating-point comparator ports. */
class FpCmpIO extends Bundle {
  val fmtOH = Input(UInt(FpFormatTable.numFormats.W))
  val rawA = Input(UInt(31.W))
  val rawB = Input(UInt(31.W))
  val aSign = Input(Bool())
  val aIsZero = Input(Bool())
  val aIsNaN = Input(Bool())
  val bSign = Input(Bool())
  val bIsZero = Input(Bool())
  val bIsNaN = Input(Bool())
  val cond = Input(UInt(Format.CmpRR.Cond.width.W))
  val result = Output(Bool())
}

/** Combinational comparator over masked native magnitude bits (order-preserving
  * across all supported non-NaN encodings), parallel sign/zero/NaN flags, and
  * 4-bit `[U, L, G, E]` ISA condition mask.
  */
class FpCmp extends Module {
  require(
    FpFormatTable.specs.forall(s => s.expBits + s.fracBits + s.shift <= 31),
    "all format magnitude bits must fit within bits [30:0]"
  )

  val io = IO(new FpCmpIO)

  // Mask off sign, unused upper bits, and TF32 ignored low bits so the 31-bit
  // comparator runs directly on raw operands in parallel with NaN/zero unpack.
  private val magMask = FpFormatTable.constByFmt(io.fmtOH, 31)(_.magMask)
  private val magA = io.rawA & magMask
  private val magB = io.rawB & magMask

  private val magEq = magA === magB
  private val magLt = magA < magB
  private val magGt = !magEq && !magLt

  private val isU = io.aIsNaN || io.bIsNaN
  private val bothZero = io.aIsZero && io.bIsZero
  private val sameSign = io.aSign === io.bSign

  private val isE = !isU && (bothZero || (sameSign && magEq))
  private val isL =
    !isU && !bothZero && Mux(
      sameSign,
      Mux(io.aSign, magGt, magLt),
      io.aSign
    )
  private val isG =
    !isU && !bothZero && Mux(
      sameSign,
      Mux(io.aSign, magLt, magGt),
      !io.aSign
    )

  io.result := (io.cond & Cat(isU, isL, isG, isE)).orR
}
