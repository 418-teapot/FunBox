package funbox.core

import chisel3._
import chisel3.simulator.EphemeralSimulator._
import funbox.core.fpu._
import funbox.isa._
import org.scalatest.flatspec.AnyFlatSpec

class DecoderSpec extends AnyFlatSpec {
  // Golden instruction encodings verified against isa/src/instruction/spec.rs:
  // r5 = add.sat r12, r29 : s32
  private val addGolden = BigInt("100c414c74000000", 16)

  // r63 = add.rne r1, 0xdeadbeef : u64
  private val addiGolden = BigInt("10808fc1deadbeef", 16)

  // @p3 r7 = load.cg global[r2-16] : s16
  private val loadGolden = BigInt("3014b1c201fffff0", 16)

  // @pt shared[r4+64] = store.wt r9 : u32
  private val storeGolden = BigInt("30ab700424000040", 16)

  // @!p3 br -2
  private val brNegGolden = BigInt("0100300002fffffe", 16)

  // exit
  private val exitGolden = BigInt("0080000000000000", 16)

  // p3 = cmp.lt r12, r29 : s32
  private val cmpGolden = BigInt("200d00cc74000000", 16)

  // p6 = cmp.ge r1, 0xdeadbeef : u64
  private val cmpiGolden = BigInt("2080c181deadbeef", 16)

  private val allFloats = FpFormatTable.specs.map(_.opType)

  "Decoder" should "decode integer ADD and mask wbEn when rd == 0" in {
    simulate(new Decoder) { dut =>
      dut.io.word.poke(addGolden.U(64.W))
      dut.clock.step()
      dut.io.out.func.expect(FuncType.Alu)
      dut.io.out.opType.expect(OperandType.S32.U)
      dut.io.out.sat.expect(true.B)
      dut.io.out.useImm.expect(false.B)
      dut.io.out.rd.expect(5.U)
      dut.io.out.rs1.expect(12.U)
      dut.io.out.rs2.expect(29.U)
      dut.io.out.wbEn.expect(true.B)

      val addR0 = Encoding.encodeAdd(
        opType = OperandType.U64,
        rd = 0,
        rs1 = 3,
        rs2 = 4
      )
      dut.io.word.poke(addR0.U(64.W))
      dut.clock.step()
      dut.io.out.func.expect(FuncType.Alu)
      dut.io.out.rd.expect(0.U)
      dut.io.out.useImm.expect(false.B)
      dut.io.out.wbEn.expect(false.B)
    }
  }

  it should "decode integer ADDI instruction fields and immediate" in {
    simulate(new Decoder) { dut =>
      dut.io.word.poke(addiGolden.U(64.W))
      dut.clock.step()
      dut.io.out.func.expect(FuncType.Alu)
      dut.io.out.opType.expect(OperandType.U64.U)
      dut.io.out.sat.expect(false.B)
      dut.io.out.useImm.expect(true.B)
      dut.io.out.rd.expect(63.U)
      dut.io.out.rs1.expect(1.U)
      dut.io.out.imm.expect("hdeadbeef".U)
      dut.io.out.wbEn.expect(true.B)
    }
  }

  it should "decode all 12 float ADD and ADDI with valid rounding into FuncType.Fpu and mask wbEn when rd == 0" in {
    val validRoundings = Seq(
      RoundingMode.Rne,
      RoundingMode.Rtz,
      RoundingMode.Rdn,
      RoundingMode.Rup,
      RoundingMode.Rmm
    )

    simulate(new Decoder) { dut =>
      for {
        opType <- allFloats
        rnd <- validRoundings
      } {
        val addWord = Encoding.encodeAdd(
          opType = opType,
          rounding = rnd,
          sat = true,
          rd = 5,
          rs1 = 12,
          rs2 = 29
        )
        dut.io.word.poke(addWord.U(64.W))
        dut.clock.step()
        dut.io.out.func.expect(FuncType.Fpu)
        dut.io.out.fpOp.expect(FpOp.Add)
        dut.io.out.fpFmtOH.expect(FpFormatTable.fmtOHLit(opType).U)
        dut.io.out.opType.expect(opType.U)
        dut.io.out.rounding.expect(rnd.U)
        dut.io.out.sat.expect(true.B)
        dut.io.out.useImm.expect(false.B)
        dut.io.out.rd.expect(5.U)
        dut.io.out.rs1.expect(12.U)
        dut.io.out.rs2.expect(29.U)
        dut.io.out.wbEn.expect(true.B)

        val addiWord = Encoding.encodeAddi(
          opType = opType,
          rounding = rnd,
          sat = false,
          rd = 7,
          rs1 = 3,
          imm = 0x3f800000L
        )
        dut.io.word.poke(addiWord.U(64.W))
        dut.clock.step()
        dut.io.out.func.expect(FuncType.Fpu)
        dut.io.out.fpOp.expect(FpOp.Add)
        dut.io.out.fpFmtOH.expect(FpFormatTable.fmtOHLit(opType).U)
        dut.io.out.opType.expect(opType.U)
        dut.io.out.rounding.expect(rnd.U)
        dut.io.out.sat.expect(false.B)
        dut.io.out.useImm.expect(true.B)
        dut.io.out.rd.expect(7.U)
        dut.io.out.rs1.expect(3.U)
        dut.io.out.imm.expect("h3f800000".U)
        dut.io.out.wbEn.expect(true.B)
      }

      val fpAddR0 = Encoding.encodeAdd(
        opType = OperandType.F32,
        rounding = RoundingMode.Rne,
        rd = 0,
        rs1 = 1,
        rs2 = 2
      )
      dut.io.word.poke(fpAddR0.U(64.W))
      dut.clock.step()
      dut.io.out.func.expect(FuncType.Fpu)
      dut.io.out.rd.expect(0.U)
      dut.io.out.wbEn.expect(false.B)
    }
  }

  it should "downgrade invalid rounding, Bool, reserved type codes, and unknown opcodes to FuncType.None with wbEn = false" in {
    val invalidRoundings = Seq(RoundingMode.None, 6, 7)
    val reservedTypes = Seq(20, 30)

    simulate(new Decoder) { dut =>
      val invalidRoundingWords = for {
        opType <- allFloats
        rnd <- invalidRoundings
        word <- Seq(
          Encoding.encodeAdd(
            opType = opType,
            rounding = rnd,
            rd = 1,
            rs1 = 2,
            rs2 = 3
          ),
          Encoding.encodeAddi(
            opType = opType,
            rounding = rnd,
            rd = 1,
            rs1 = 2,
            imm = 0x3f800000L
          )
        )
      } yield word

      val reservedTypeWords = reservedTypes.flatMap { opType =>
        Seq(
          Encoding.encodeAdd(
            opType = opType,
            rounding = RoundingMode.Rne,
            rd = 1,
            rs1 = 2,
            rs2 = 3
          ),
          Encoding.encodeAddi(
            opType = opType,
            rounding = RoundingMode.Rne,
            rd = 1,
            rs1 = 2,
            imm = 1L
          )
        )
      }

      val boolAddi = Encoding.encodeAddi(
        opType = OperandType.Bool,
        rd = 2,
        rs1 = 1,
        imm = 1L
      )
      val reservedMaxWord = BigInt("ff80000000000000", 16)
      val vectorTaggedWords = Seq(
        addGolden,
        addiGolden,
        loadGolden,
        storeGolden,
        brNegGolden,
        exitGolden,
        cmpGolden,
        cmpiGolden
      ).map(_ | OpcodeField.Vector.place(1))
      val undefinedGroupWords = (4 to 7).map { group =>
        OpcodeField.Group.place(group) | OpcodeField.Minor.place(0) |
          Format.CmpRR.Cond.place(Condition.Oeq) | Format.RR.Rd.place(1)
      }
      val undefinedMinorWords = Seq(
        (OpcodeGroup.Control, 0),
        (OpcodeGroup.Control, 3),
        (OpcodeGroup.Control, 31),
        (OpcodeGroup.Arithmetic, 2),
        (OpcodeGroup.Arithmetic, 31),
        (OpcodeGroup.Comparison, 2),
        (OpcodeGroup.Comparison, 31),
        (OpcodeGroup.Memory, 2),
        (OpcodeGroup.Memory, 31)
      ).map { case (group, minor) =>
        OpcodeField.Group.place(group) | OpcodeField.Minor.place(minor) |
          Format.CmpRR.Cond.place(Condition.Oeq) | Format.RR.Rd.place(1) |
          Format.CmpRR.Pd.place(1)
      }
      val invalidWords =
        invalidRoundingWords ++ reservedTypeWords ++
          Seq(boolAddi, BigInt(0), reservedMaxWord) ++
          vectorTaggedWords ++ undefinedGroupWords ++ undefinedMinorWords

      invalidWords.foreach { word =>
        dut.io.word.poke(word.U(64.W))
        dut.clock.step()
        dut.io.out.func.expect(FuncType.None)
        dut.io.out.wbEn.expect(false.B)
        dut.io.out.predWbEn.expect(false.B)
        dut.io.out.isCmp.expect(false.B)
        dut.io.out.isExit.expect(false.B)
        dut.io.out.mem.isStore.expect(false.B)
      }
    }
  }

  it should "decode LOAD into FuncType.Lsu with MemCtrl and mask wbEn when rd == 0" in {
    simulate(new Decoder) { dut =>
      dut.io.word.poke(loadGolden.U(64.W))
      dut.clock.step()
      dut.io.out.func.expect(FuncType.Lsu)
      dut.io.out.rd.expect(7.U)
      dut.io.out.rs1.expect(2.U)
      dut.io.out.wbEn.expect(true.B)
      dut.io.out.mem.isStore.expect(false.B)
      dut.io.out.mem.space.expect(AddressSpace.Global.U)
      dut.io.out.mem.accessWidth.expect(AccessWidth.W16.U)
      dut.io.out.mem.cache.expect(CachePolicy.Cg.U)
      dut.io.out.mem.pred.expect(3.U)
      dut.io.out.predInv.expect(false.B)
      dut.io.out.mem.ext.expect(true.B)
      dut.io.out.mem.offset.expect("hfffff0".U)

      val loadNeg = Encoding.encodeLoad(
        space = AddressSpace.Global,
        width = AccessWidth.W16,
        cache = CachePolicy.Cg,
        pred = 3,
        predInv = true,
        rd = 7,
        base = 2,
        ext = Extension.Sign,
        offset = -16
      )
      dut.io.word.poke(loadNeg.U(64.W))
      dut.clock.step()
      dut.io.out.func.expect(FuncType.Lsu)
      dut.io.out.predInv.expect(true.B)
      dut.io.out.mem.pred.expect(3.U)

      val loadR0 = Encoding.encodeLoad(
        space = AddressSpace.Generic,
        width = AccessWidth.W8,
        cache = CachePolicy.Ca,
        pred = IsaConstants.PredTrue,
        rd = 0,
        base = 5,
        ext = Extension.Zero,
        offset = 12
      )
      dut.io.word.poke(loadR0.U(64.W))
      dut.clock.step()
      dut.io.out.func.expect(FuncType.Lsu)
      dut.io.out.rd.expect(0.U)
      dut.io.out.rs1.expect(5.U)
      dut.io.out.wbEn.expect(false.B)
      dut.io.out.mem.isStore.expect(false.B)
      dut.io.out.mem.ext.expect(false.B)
      dut.io.out.mem.offset.expect(12.U)
    }
  }

  it should "decode STORE into FuncType.Lsu with isStore = true and wbEn = false" in {
    simulate(new Decoder) { dut =>
      dut.io.word.poke(storeGolden.U(64.W))
      dut.clock.step()
      dut.io.out.func.expect(FuncType.Lsu)
      dut.io.out.rs1.expect(4.U)
      dut.io.out.rs2.expect(9.U)
      dut.io.out.wbEn.expect(false.B)
      dut.io.out.mem.isStore.expect(true.B)
      dut.io.out.mem.space.expect(AddressSpace.Shared.U)
      dut.io.out.mem.accessWidth.expect(AccessWidth.W32.U)
      dut.io.out.mem.cache.expect(CachePolicy.Wt.U)
      dut.io.out.mem.pred.expect(IsaConstants.PredTrue.U)
      dut.io.out.predInv.expect(false.B)
      dut.io.out.mem.offset.expect(64.U)

      val storeNeg = Encoding.encodeStore(
        space = AddressSpace.Shared,
        width = AccessWidth.W32,
        cache = CachePolicy.Wt,
        pred = IsaConstants.PredTrue,
        predInv = true,
        base = 4,
        rs = 9,
        offset = 64
      )
      dut.io.word.poke(storeNeg.U(64.W))
      dut.clock.step()
      dut.io.out.func.expect(FuncType.Lsu)
      dut.io.out.predInv.expect(true.B)
      dut.io.out.mem.pred.expect(IsaConstants.PredTrue.U)
      dut.io.out.mem.isStore.expect(true.B)
    }
  }

  it should "decode BR and EXIT with shared pred/predInv/offset and disable writebacks" in {
    simulate(new Decoder) { dut =>
      dut.io.word.poke(brNegGolden.U(64.W))
      dut.clock.step()
      dut.io.out.func.expect(FuncType.Bru)
      dut.io.out.isExit.expect(false.B)
      dut.io.out.wbEn.expect(false.B)
      dut.io.out.predWbEn.expect(false.B)
      dut.io.out.mem.pred.expect(3.U)
      dut.io.out.predInv.expect(true.B)
      dut.io.out.mem.offset.expect("hfffffe".U)

      val brForward = Encoding.encodeBr(
        pred = IsaConstants.PredTrue,
        predInv = false,
        offset = 4
      )
      dut.io.word.poke(brForward.U(64.W))
      dut.clock.step()
      dut.io.out.func.expect(FuncType.Bru)
      dut.io.out.isExit.expect(false.B)
      dut.io.out.wbEn.expect(false.B)
      dut.io.out.predWbEn.expect(false.B)
      dut.io.out.mem.pred.expect(IsaConstants.PredTrue.U)
      dut.io.out.predInv.expect(false.B)
      dut.io.out.mem.offset.expect(4.U)

      dut.io.word.poke(exitGolden.U(64.W))
      dut.clock.step()
      dut.io.out.func.expect(FuncType.Bru)
      dut.io.out.isExit.expect(true.B)
      dut.io.out.wbEn.expect(false.B)
      dut.io.out.predWbEn.expect(false.B)

      dut.io.word.poke(BigInt("00ffffffffffffff", 16).U(64.W))
      dut.clock.step()
      dut.io.out.func.expect(FuncType.Bru)
      dut.io.out.isExit.expect(true.B)
      dut.io.out.wbEn.expect(false.B)
      dut.io.out.predWbEn.expect(false.B)
    }
  }

  it should "decode integer CMP and CMPI across all 8 integer types and 6 conditions, and mask predWbEn for pt" in {
    val intTypes = Seq(
      OperandType.U64,
      OperandType.S64,
      OperandType.U32,
      OperandType.S32,
      OperandType.U16,
      OperandType.S16,
      OperandType.U8,
      OperandType.S8
    )
    val intConds = Seq(
      Condition.Oeq,
      Condition.Ogt,
      Condition.Oge,
      Condition.Olt,
      Condition.Ole,
      Condition.One
    )

    simulate(new Decoder) { dut =>
      dut.io.word.poke(cmpGolden.U(64.W))
      dut.clock.step()
      dut.io.out.func.expect(FuncType.Alu)
      dut.io.out.isCmp.expect(true.B)
      dut.io.out.opType.expect(OperandType.S32.U)
      dut.io.out.cond.expect(Condition.Olt.U)
      dut.io.out.pd.expect(3.U)
      dut.io.out.rs1.expect(12.U)
      dut.io.out.rs2.expect(29.U)
      dut.io.out.useImm.expect(false.B)
      dut.io.out.wbEn.expect(false.B)
      dut.io.out.predWbEn.expect(true.B)

      dut.io.word.poke(cmpiGolden.U(64.W))
      dut.clock.step()
      dut.io.out.func.expect(FuncType.Alu)
      dut.io.out.isCmp.expect(true.B)
      dut.io.out.opType.expect(OperandType.U64.U)
      dut.io.out.cond.expect(Condition.Oge.U)
      dut.io.out.pd.expect(6.U)
      dut.io.out.rs1.expect(1.U)
      dut.io.out.imm.expect("hdeadbeef".U)
      dut.io.out.useImm.expect(true.B)
      dut.io.out.wbEn.expect(false.B)
      dut.io.out.predWbEn.expect(true.B)

      for {
        opType <- intTypes
        cond <- intConds
      } {
        val cmpWord = Encoding.encodeCmp(
          opType = opType,
          cond = cond,
          pd = 2,
          rs1 = 5,
          rs2 = 6
        )
        dut.io.word.poke(cmpWord.U(64.W))
        dut.clock.step()
        dut.io.out.func.expect(FuncType.Alu)
        dut.io.out.isCmp.expect(true.B)
        dut.io.out.useImm.expect(false.B)
        dut.io.out.wbEn.expect(false.B)
        dut.io.out.predWbEn.expect(true.B)

        val cmpiWord = Encoding.encodeCmpi(
          opType = opType,
          cond = cond,
          pd = IsaConstants.PredTrue,
          rs1 = 7,
          imm = 0x12345678L
        )
        dut.io.word.poke(cmpiWord.U(64.W))
        dut.clock.step()
        dut.io.out.func.expect(FuncType.Alu)
        dut.io.out.isCmp.expect(true.B)
        dut.io.out.useImm.expect(true.B)
        dut.io.out.wbEn.expect(false.B)
        dut.io.out.predWbEn.expect(false.B)
      }
    }
  }

  it should "decode all 12 float CMP/CMPI across all 16 conditions ignoring rounding, mask pt, and keep invalid int/Bool CMP as FuncType.None" in {
    val invalidIntConds = Seq(
      Condition.False,
      Condition.Ord,
      Condition.Uno,
      Condition.Ueq,
      Condition.Ugt,
      Condition.Uge,
      Condition.Ult,
      Condition.Ule,
      Condition.Une,
      Condition.True
    )

    simulate(new Decoder) { dut =>
      for {
        cond <- invalidIntConds
        word <- Seq(
          Encoding.encodeCmp(OperandType.U64, cond, pd = 1, rs1 = 2, rs2 = 3),
          Encoding.encodeCmpi(
            OperandType.S32,
            cond,
            pd = 1,
            rs1 = 2,
            imm = 5L
          )
        )
      } {
        dut.io.word.poke(word.U(64.W))
        dut.clock.step()
        dut.io.out.func.expect(FuncType.None)
        dut.io.out.isCmp.expect(false.B)
        dut.io.out.wbEn.expect(false.B)
        dut.io.out.predWbEn.expect(false.B)
      }

      for (cond <- Seq(Condition.Oeq, Condition.Uno)) {
        for (
          word <- Seq(
            Encoding.encodeCmp(
              OperandType.Bool,
              cond,
              pd = 1,
              rs1 = 2,
              rs2 = 3
            ),
            Encoding.encodeCmpi(
              OperandType.Bool,
              cond,
              pd = 1,
              rs1 = 2,
              imm = 1L
            )
          )
        ) {
          dut.io.word.poke(word.U(64.W))
          dut.clock.step()
          dut.io.out.func.expect(FuncType.None)
          dut.io.out.isCmp.expect(false.B)
          dut.io.out.wbEn.expect(false.B)
          dut.io.out.predWbEn.expect(false.B)
        }
      }

      for {
        opType <- allFloats
        cond <- 0 until 16
      } {
        val cmpWord = Encoding.encodeCmp(
          opType = opType,
          cond = cond,
          pd = 2,
          rs1 = 5,
          rs2 = 6
        )
        dut.io.word.poke(cmpWord.U(64.W))
        dut.clock.step()
        dut.io.out.func.expect(FuncType.Fpu)
        dut.io.out.fpOp.expect(FpOp.Cmp)
        dut.io.out.fpFmtOH.expect(FpFormatTable.fmtOHLit(opType).U)
        dut.io.out.isCmp.expect(true.B)
        dut.io.out.cond.expect(cond.U)
        dut.io.out.pd.expect(2.U)
        dut.io.out.useImm.expect(false.B)
        dut.io.out.wbEn.expect(false.B)
        dut.io.out.predWbEn.expect(true.B)

        val cmpiWord = Encoding.encodeCmpi(
          opType = opType,
          cond = cond,
          pd = IsaConstants.PredTrue,
          rs1 = 7,
          imm = 0x3f800000L
        )
        dut.io.word.poke(cmpiWord.U(64.W))
        dut.clock.step()
        dut.io.out.func.expect(FuncType.Fpu)
        dut.io.out.fpOp.expect(FpOp.Cmp)
        dut.io.out.fpFmtOH.expect(FpFormatTable.fmtOHLit(opType).U)
        dut.io.out.isCmp.expect(true.B)
        dut.io.out.cond.expect(cond.U)
        dut.io.out.pd.expect(IsaConstants.PredTrue.U)
        dut.io.out.useImm.expect(true.B)
        dut.io.out.imm.expect("h3f800000".U)
        dut.io.out.wbEn.expect(false.B)
        dut.io.out.predWbEn.expect(false.B)
      }
    }
  }
}
