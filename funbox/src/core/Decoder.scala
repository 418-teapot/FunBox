package funbox.core

import chisel3._
import chisel3.util._
import chisel3.util.experimental.decode._
import funbox.core.fpu._
import funbox.isa._

/** Execution unit dispatch target selected by instruction decoding. */
object FuncType extends ChiselEnum {
  val None, Alu, Fpu, Lsu, Bru = Value
}

/** Memory access control fields decoded for load/store instructions. */
class MemCtrl extends Bundle {
  val isStore = Bool()
  val space = UInt(Format.Load.Space.width.W)
  val accessWidth = UInt(Format.Load.Width.width.W)
  val cache = UInt(Format.Load.Cache.width.W)
  val pred = UInt(Format.Load.Pred.width.W)
  val ext = Bool()
  val offset = UInt(Format.Load.Offset.width.W)
}

/** Decoded control and operand bundle latched between decode and execute. */
class DecodedInst extends Bundle {
  val func = FuncType()
  val fpOp = FpOp()
  val fpFmtOH = UInt(FpFormatTable.numFormats.W)
  val opType = UInt(Format.RR.Type.width.W)
  val rounding = UInt(Format.RR.Rounding.width.W)
  val sat = Bool()
  val isCmp = Bool()
  val cond = UInt(Format.CmpRR.Cond.width.W)
  val pd = UInt(IsaConstants.PredAddrWidth.W)
  val useImm = Bool()
  val imm = UInt(Format.RI.Imm.width.W)
  val rs1 = UInt(IsaConstants.GprAddrWidth.W)
  val rs2 = UInt(IsaConstants.GprAddrWidth.W)
  val rd = UInt(IsaConstants.GprAddrWidth.W)
  val wbEn = Bool()
  val predWbEn = Bool()
  val predInv = Bool()
  val isExit = Bool()
  val mem = new MemCtrl
}

/** Combinational 64-bit instruction word input and decoded output. */
class DecoderIO extends Bundle {
  val word = Input(UInt(IsaConstants.InstrWidth.W))
  val out = Output(new DecodedInst)
}

/** Table-driven decoder over `Cat(Opcode, Type)`; masks `wbEn` for `r0` and
  * `predWbEn` for `pt`.
  */
class Decoder extends Module {
  // Assumes integer types in 0..7 (`b00???`), rounding modes in 1..5,
  // integer comparison conditions in 1..6, and shared cross-format fields.
  require(OperandType.U64 == 0 && OperandType.S8 == 7)
  require(RoundingMode.Rne == 1 && RoundingMode.Rmm == 5)
  require(Condition.Oeq == 1 && Condition.One == 6)
  require(Format.RR.Type == Format.RI.Type)
  require(Format.RR.Rounding == Format.RI.Rounding)
  require(Format.RR.Sat == Format.RI.Sat)
  require(Format.RR.Rd == Format.RI.Rd)
  require(Format.RR.Rs1 == Format.RI.Rs1)
  require(Format.RR.Type == Format.CmpRR.Type)
  require(Format.RR.Rs1 == Format.CmpRR.Rs1)
  require(Format.RR.Rs2 == Format.CmpRR.Rs2)
  require(Format.CmpRR.Type == Format.CmpRI.Type)
  require(Format.CmpRR.Cond == Format.CmpRI.Cond)
  require(Format.CmpRR.Pd == Format.CmpRI.Pd)
  require(Format.CmpRR.Rs1 == Format.CmpRI.Rs1)
  require(Format.RI.Imm == Format.CmpRI.Imm)
  require(Format.RR.Rd == Format.Load.Rd)
  require(Format.RR.Rs1 == Format.Load.Base)
  require(Format.RR.Rs1 == Format.Store.Base)
  require(Format.RR.Rs2 == Format.Store.Rs)
  require(Format.Load.Space == Format.Store.Space)
  require(Format.Load.Width == Format.Store.Width)
  require(Format.Load.Cache == Format.Store.Cache)
  require(Format.Load.Pred == Format.Store.Pred)
  require(Format.Load.Pred == Format.Br.Pred)
  require(Format.Load.PredInv == Format.Store.PredInv)
  require(Format.Load.PredInv == Format.Br.PredInv)
  require(Format.Load.Offset == Format.Store.Offset)
  require(Format.Load.Offset == Format.Br.Offset)

  val io = IO(new DecoderIO)

  private case class InstPattern(
      opcode: Int,
      typePat: BitPat,
      func: FuncType.Type,
      fpOp: FpOp.Type = FpOp.Add,
      useImm: Option[Boolean],
      isStore: Option[Boolean],
      wbEn: Boolean,
      isCmp: Boolean = false,
      predWbEn: Boolean = false,
      isExit: Boolean = false
  ) extends DecodePattern {
    override def bitPat: BitPat =
      BitPat(opcode.U(Format.Opcode.width.W)) ## typePat
  }

  private object FuncTypeField extends DecodeField[InstPattern, UInt] {
    override def name: String = "func"
    override def chiselType: UInt = UInt(FuncType.getWidth.W)
    override def default: BitPat =
      BitPat(FuncType.None.litValue.U(FuncType.getWidth.W))
    override def genTable(p: InstPattern): BitPat =
      BitPat(p.func.litValue.U(FuncType.getWidth.W))
  }

  private object FpOpField extends DecodeField[InstPattern, UInt] {
    override def name: String = "fpOp"
    override def chiselType: UInt = UInt(FpOp.getWidth.W)
    override def default: BitPat =
      BitPat(FpOp.Add.litValue.U(FpOp.getWidth.W))
    override def genTable(p: InstPattern): BitPat =
      BitPat(p.fpOp.litValue.U(FpOp.getWidth.W))
  }

  private object UseImmField extends BoolDecodeField[InstPattern] {
    override def name: String = "useImm"
    override def default: BitPat = dc
    override def genTable(p: InstPattern): BitPat = p.useImm match {
      case Some(true)  => y
      case Some(false) => n
      case None        => dc
    }
  }

  private object IsStoreField extends BoolDecodeField[InstPattern] {
    override def name: String = "isStore"
    override def default: BitPat = dc
    override def genTable(p: InstPattern): BitPat = p.isStore match {
      case Some(true)  => y
      case Some(false) => n
      case None        => dc
    }
  }

  private object WbEnField extends BoolDecodeField[InstPattern] {
    override def name: String = "wbEn"
    override def default: BitPat = n
    override def genTable(p: InstPattern): BitPat = if (p.wbEn) y else n
  }

  private object IsCmpField extends BoolDecodeField[InstPattern] {
    override def name: String = "isCmp"
    override def default: BitPat = n
    override def genTable(p: InstPattern): BitPat = if (p.isCmp) y else n
  }

  private object PredWbEnField extends BoolDecodeField[InstPattern] {
    override def name: String = "predWbEn"
    override def default: BitPat = n
    override def genTable(p: InstPattern): BitPat = if (p.predWbEn) y else n
  }

  private object IsExitField extends BoolDecodeField[InstPattern] {
    override def name: String = "isExit"
    override def default: BitPat = n
    override def genTable(p: InstPattern): BitPat = if (p.isExit) y else n
  }

  private val intTypePat = BitPat("b00???")
  private val anyTypePat = BitPat("b?????")
  private val fpPatterns = FpFormatTable.specs.flatMap { spec =>
    val fpTypePat = BitPat(spec.opType.U(Format.RR.Type.width.W))
    Seq(
      InstPattern(
        Opcode.Add,
        fpTypePat,
        FuncType.Fpu,
        useImm = Some(false),
        isStore = None,
        wbEn = true
      ),
      InstPattern(
        Opcode.Addi,
        fpTypePat,
        FuncType.Fpu,
        useImm = Some(true),
        isStore = None,
        wbEn = true
      ),
      InstPattern(
        Opcode.Cmp,
        fpTypePat,
        FuncType.Fpu,
        fpOp = FpOp.Cmp,
        useImm = Some(false),
        isStore = None,
        wbEn = false,
        isCmp = true,
        predWbEn = true
      ),
      InstPattern(
        Opcode.Cmpi,
        fpTypePat,
        FuncType.Fpu,
        fpOp = FpOp.Cmp,
        useImm = Some(true),
        isStore = None,
        wbEn = false,
        isCmp = true,
        predWbEn = true
      )
    )
  }
  private val patterns = Seq(
    InstPattern(
      Opcode.Add,
      intTypePat,
      FuncType.Alu,
      useImm = Some(false),
      isStore = None,
      wbEn = true
    ),
    InstPattern(
      Opcode.Addi,
      intTypePat,
      FuncType.Alu,
      useImm = Some(true),
      isStore = None,
      wbEn = true
    ),
    InstPattern(
      Opcode.Cmp,
      intTypePat,
      FuncType.Alu,
      useImm = Some(false),
      isStore = None,
      wbEn = false,
      isCmp = true,
      predWbEn = true
    ),
    InstPattern(
      Opcode.Cmpi,
      intTypePat,
      FuncType.Alu,
      useImm = Some(true),
      isStore = None,
      wbEn = false,
      isCmp = true,
      predWbEn = true
    ),
    InstPattern(
      Opcode.Load,
      anyTypePat,
      FuncType.Lsu,
      useImm = None,
      isStore = Some(false),
      wbEn = true
    ),
    InstPattern(
      Opcode.Store,
      anyTypePat,
      FuncType.Lsu,
      useImm = None,
      isStore = Some(true),
      wbEn = false
    ),
    InstPattern(
      Opcode.Br,
      anyTypePat,
      FuncType.Bru,
      useImm = None,
      isStore = None,
      wbEn = false
    ),
    InstPattern(
      Opcode.Exit,
      anyTypePat,
      FuncType.Bru,
      useImm = None,
      isStore = None,
      wbEn = false,
      isExit = true
    )
  ) ++ fpPatterns

  private val table = new DecodeTable(
    patterns,
    Seq(
      FuncTypeField,
      FpOpField,
      UseImmField,
      IsStoreField,
      WbEnField,
      IsCmpField,
      PredWbEnField,
      IsExitField
    )
  )

  private val w = io.word
  private val key = Cat(Format.Opcode(w), Format.RR.Type(w))
  private val ctrl = table.decode(key)

  private val rawFunc = FuncType.safe(ctrl(FuncTypeField))._1
  private val rawIsCmp = ctrl(IsCmpField)
  private val rawRounding = Format.RR.Rounding(w)
  private val validRounding =
    rawRounding >= RoundingMode.Rne.U && rawRounding <= RoundingMode.Rmm.U
  private val fpInvalid =
    (rawFunc === FuncType.Fpu) && !rawIsCmp && !validRounding
  private val rawCond = Format.CmpRR.Cond(w)
  private val rawPd = Format.CmpRR.Pd(w)
  private val validIntCond =
    rawCond >= Condition.Oeq.U && rawCond <= Condition.One.U
  private val cmpInvalid =
    (rawFunc === FuncType.Alu) && rawIsCmp && !validIntCond
  private val instInvalid = fpInvalid || cmpInvalid

  io.out.func := Mux(instInvalid, FuncType.None, rawFunc)
  io.out.fpOp := FpOp.safe(ctrl(FpOpField))._1
  io.out.fpFmtOH := FpFormatTable.encodeFmtOH(Format.RR.Type(w))
  io.out.opType := Format.RR.Type(w)
  io.out.rounding := rawRounding
  io.out.sat := Format.RR.Sat.bit(w)
  io.out.isCmp := rawIsCmp && !instInvalid
  io.out.cond := rawCond
  io.out.pd := rawPd
  io.out.useImm := ctrl(UseImmField)
  io.out.imm := Format.RI.Imm(w)
  io.out.rs1 := Format.RR.Rs1(w)
  io.out.rs2 := Format.RR.Rs2(w)
  io.out.rd := Format.RR.Rd(w)
  io.out.wbEn := ctrl(WbEnField) && !instInvalid && (Format.RR.Rd(w) =/= 0.U)
  io.out.predWbEn :=
    ctrl(PredWbEnField) && !instInvalid && (rawPd =/= IsaConstants.PredTrue.U)
  io.out.predInv := Format.Load.PredInv.bit(w)
  io.out.isExit := ctrl(IsExitField) && !instInvalid
  io.out.mem.isStore := ctrl(IsStoreField)
  io.out.mem.space := Format.Load.Space(w)
  io.out.mem.accessWidth := Format.Load.Width(w)
  io.out.mem.cache := Format.Load.Cache(w)
  io.out.mem.pred := Format.Load.Pred(w)
  io.out.mem.ext := Format.Load.Ext.bit(w)
  io.out.mem.offset := Format.Load.Offset(w)
}
