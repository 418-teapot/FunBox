package funbox.core.fpu

import chisel3._
import chisel3.util.Cat
import funbox.isa._

/** Combinational floating-point comparator ports. */
class FpCmpIO extends Bundle {
  val a = Input(new FpInternal)
  val b = Input(new FpInternal)
  val cond = Input(UInt(Format.CmpRR.Cond.width.W))
  val result = Output(Bool())
}

/** Combinational comparator over unpacked `FpInternal` operands and 4-bit
  * `[U, L, G, E]` ISA condition mask.
  */
class FpCmp extends Module {
  val io = IO(new FpCmpIO)

  private val a = io.a
  private val b = io.b

  private val isU = a.isNaN || b.isNaN
  private val bothZero = a.isZero && b.isZero

  private val magA = Cat(a.isInf, a.rawExp, a.sig)
  private val magB = Cat(b.isInf, b.rawExp, b.sig)
  private val magEq = magA === magB
  private val magLt = magA < magB

  private val isE = !isU && (bothZero || ((a.sign === b.sign) && magEq))
  private val isL =
    !isU && !bothZero && Mux(
      a.sign =/= b.sign,
      a.sign,
      !magEq && (a.sign ^ magLt)
    )
  private val isG = !isU && !isE && !isL

  io.result := (io.cond & Cat(isU, isL, isG, isE)).orR
}
