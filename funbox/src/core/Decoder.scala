package funbox.core

import chisel3._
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

/** Structured `1 + 3 + 5` decoder over `V`, `Group`, and `Minor`; masks `wbEn`
  * for `r0` and `predWbEn` for `pt`.
  */
class Decoder extends Module {
  require(OperandType.U64 == 0 && OperandType.S8 == 7)
  require(RoundingMode.Rne == 1 && RoundingMode.Rmm == 5)
  require(Condition.Oeq == 1 && Condition.One == 6)
  require(OpcodeMinor.Add == 0 && OpcodeMinor.Addi == 1)
  require(OpcodeMinor.Cmp == 0 && OpcodeMinor.Cmpi == 1)
  require(OpcodeMinor.Load == 0 && OpcodeMinor.Store == 1)
  require(OpcodeMinor.Exit == 1 && OpcodeMinor.Br == 2)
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

  private val w = io.word
  private val isScalar = !OpcodeField.Vector.bit(w)
  private val group = OpcodeField.Group(w)
  private val minor = OpcodeField.Minor(w)

  private val opType = Format.RR.Type(w)
  private val isInt = OperandType.isInt(opType)
  private val fpFmtOH = FpFormatTable.encodeFmtOH(opType)
  private val isFp = fpFmtOH.orR

  private val rawRounding = Format.RR.Rounding(w)
  private val validRounding =
    rawRounding >= RoundingMode.Rne.U && rawRounding <= RoundingMode.Rmm.U

  private val rawCond = Format.CmpRR.Cond(w)
  private val validIntCond =
    rawCond >= Condition.Oeq.U && rawCond <= Condition.One.U

  private val rawPd = Format.CmpRR.Pd(w)
  private val rawRd = Format.RR.Rd(w)

  private val isControl = isScalar && (group === OpcodeGroup.Control.U)
  private val isExit = isControl && (minor === OpcodeMinor.Exit.U)
  private val isBr = isControl && (minor === OpcodeMinor.Br.U)

  private val isArith = isScalar && (group === OpcodeGroup.Arithmetic.U)
  private val isAdd =
    isArith && (minor === OpcodeMinor.Add.U || minor === OpcodeMinor.Addi.U)
  private val isValidArithInt = isAdd && isInt
  private val isValidArithFp = isAdd && isFp && validRounding

  private val isCmpGroup = isScalar && (group === OpcodeGroup.Comparison.U)
  private val isCmpInst =
    isCmpGroup && (minor === OpcodeMinor.Cmp.U || minor === OpcodeMinor.Cmpi.U)
  private val isValidCmpInt = isCmpInst && isInt && validIntCond
  private val isValidCmpFp = isCmpInst && isFp

  private val isMemGroup = isScalar && (group === OpcodeGroup.Memory.U)
  private val isLoad = isMemGroup && (minor === OpcodeMinor.Load.U)
  private val isStore = isMemGroup && (minor === OpcodeMinor.Store.U)

  private val func = WireDefault(FuncType.None)
  when(isExit || isBr) {
    func := FuncType.Bru
  }.elsewhen(isValidArithInt || isValidCmpInt) {
    func := FuncType.Alu
  }.elsewhen(isValidArithFp || isValidCmpFp) {
    func := FuncType.Fpu
  }.elsewhen(isLoad || isStore) {
    func := FuncType.Lsu
  }

  io.out.func := func
  io.out.fpOp := Mux(isValidCmpFp, FpOp.Cmp, FpOp.Add)
  io.out.fpFmtOH := fpFmtOH
  io.out.opType := opType
  io.out.rounding := rawRounding
  io.out.sat := Format.RR.Sat.bit(w)
  io.out.isCmp := isValidCmpInt || isValidCmpFp
  io.out.cond := rawCond
  io.out.pd := rawPd
  io.out.useImm := (isAdd || isCmpInst) && minor(0)
  io.out.imm := Format.RI.Imm(w)
  io.out.rs1 := Format.RR.Rs1(w)
  io.out.rs2 := Format.RR.Rs2(w)
  io.out.rd := rawRd
  io.out.wbEn :=
    (isValidArithInt || isValidArithFp || isLoad) && (rawRd =/= 0.U)
  io.out.predWbEn :=
    (isValidCmpInt || isValidCmpFp) && (rawPd =/= IsaConstants.PredTrue.U)
  io.out.predInv := Format.Load.PredInv.bit(w)
  io.out.isExit := isExit
  io.out.mem.isStore := isStore
  io.out.mem.space := Format.Load.Space(w)
  io.out.mem.accessWidth := Format.Load.Width(w)
  io.out.mem.cache := Format.Load.Cache(w)
  io.out.mem.pred := Format.Load.Pred(w)
  io.out.mem.ext := Format.Load.Ext.bit(w)
  io.out.mem.offset := Format.Load.Offset(w)
}
