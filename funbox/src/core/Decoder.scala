package funbox.core

import chisel3._
import chisel3.util._
import chisel3.util.experimental.decode._
import funbox.isa._

/** Execution unit dispatch target selected by instruction decoding. */
object FuncType extends ChiselEnum {
  val None, IntAlu = Value
}

/** Decoded control and operand bundle latched between decode and execute. */
class DecodedInst extends Bundle {
  val func = FuncType()
  val opType = UInt(Format.RR.Type.width.W)
  val sat = Bool()
  val useImm = Bool()
  val imm = UInt(Format.RI.Imm.width.W)
  val rs1 = UInt(IsaConstants.GprAddrWidth.W)
  val rs2 = UInt(IsaConstants.GprAddrWidth.W)
  val rd = UInt(IsaConstants.GprAddrWidth.W)
  val wbEn = Bool()
}

/** Combinational 64-bit instruction word input and decoded output. */
class DecoderIO extends Bundle {
  val word = Input(UInt(IsaConstants.InstrWidth.W))
  val out = Output(new DecodedInst)
}

/** Table-driven decoder over `Cat(Opcode, Type)`; masks `wbEn` for `r0`. */
class Decoder extends Module {
  // Assumes integer types in 0..7 (`b00???`) and shared RR/RI fields.
  require(OperandType.U64 == 0 && OperandType.S8 == 7)
  require(Format.RR.Type == Format.RI.Type)
  require(Format.RR.Sat == Format.RI.Sat)
  require(Format.RR.Rd == Format.RI.Rd)
  require(Format.RR.Rs1 == Format.RI.Rs1)

  val io = IO(new DecoderIO)

  private case class InstPattern(
      opcode: Int,
      typePat: BitPat,
      func: FuncType.Type,
      useImm: Boolean
  ) extends DecodePattern {
    override def bitPat: BitPat =
      BitPat(opcode.U(Format.Opcode.width.W)) ## typePat
  }

  private object FuncTypeField extends DecodeField[InstPattern, FuncType.Type] {
    override def name: String = "func"
    override def chiselType: FuncType.Type = FuncType()
    override def default: BitPat = BitPat(FuncType.None)
    override def genTable(p: InstPattern): BitPat = BitPat(p.func)
  }

  private object UseImmField extends BoolDecodeField[InstPattern] {
    override def name: String = "useImm"
    override def default: BitPat = dc
    override def genTable(p: InstPattern): BitPat =
      if (p.useImm) y else n
  }

  private object WbEnField extends BoolDecodeField[InstPattern] {
    override def name: String = "wbEn"
    override def default: BitPat = n
    override def genTable(p: InstPattern): BitPat = y
  }

  private val intTypePat = BitPat("b00???")
  private val patterns = Seq(
    InstPattern(Opcode.Add, intTypePat, FuncType.IntAlu, useImm = false),
    InstPattern(Opcode.Addi, intTypePat, FuncType.IntAlu, useImm = true)
  )

  private val table = new DecodeTable(
    patterns,
    Seq(FuncTypeField, UseImmField, WbEnField)
  )

  private val w = io.word
  private val key = Cat(Format.Opcode(w), Format.RR.Type(w))
  private val ctrl = table.decode(key)

  io.out.func := ctrl(FuncTypeField)
  io.out.opType := Format.RR.Type(w)
  io.out.sat := Format.RR.Sat.bit(w)
  io.out.useImm := ctrl(UseImmField)
  io.out.imm := Format.RI.Imm(w)
  io.out.rs1 := Format.RR.Rs1(w)
  io.out.rs2 := Format.RR.Rs2(w)
  io.out.rd := Format.RR.Rd(w)
  io.out.wbEn := ctrl(WbEnField) && (Format.RR.Rd(w) =/= 0.U)
}
