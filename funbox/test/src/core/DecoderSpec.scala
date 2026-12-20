package funbox.core

import chisel3._
import chisel3.simulator.EphemeralSimulator._
import funbox.core.fpu._
import funbox.isa._
import org.scalatest.flatspec.AnyFlatSpec

class DecoderSpec extends AnyFlatSpec {
  // Independent golden instruction encodings verified against isa/src/instruction/spec.rs:
  // r5 = add.sat r12, r29 : s32:
  //   opcode=0x01 << 55 = 0x0080_0000_0000_0000
  //   type=S32(3) << 50 = 0x000c_0000_0000_0000
  //   rounding=0 << 47
  //   sat=1 << 46       = 0x0000_4000_0000_0000
  //   rd=5 << 38        = 0x0000_0140_0000_0000
  //   rs1=12 << 32      = 0x0000_000c_0000_0000
  //   rs2=29 << 26      = 0x0000_0000_7400_0000
  private val addGolden = BigInt("008c414c74000000", 16)

  // r63 = add.rne r1, 0xdeadbeef : u64:
  //   opcode=0x02 << 55 = 0x0100_0000_0000_0000
  //   type=U64(0) << 50 = 0x0000_0000_0000_0000
  //   rounding=1 << 47  = 0x0000_8000_0000_0000
  //   sat=0 << 46
  //   rd=63 << 38       = 0x0000_0fc0_0000_0000
  //   rs1=1 << 32       = 0x0000_0001_0000_0000
  //   imm=0xdeadbeef    = 0x0000_0000_dead_beef
  private val addiGolden = BigInt("01008fc1deadbeef", 16)

  // @p3 r7 = load.cg global[r2-16] : s16:
  private val loadGolden = BigInt("0194b1c201fffff0", 16)

  // @pt shared[r4+64] = store.wt r9 : u32:
  private val storeGolden = BigInt("022b700424000040", 16)

  // @!p3 br -2:
  private val brNegGolden = BigInt("0380300002fffffe", 16)

  // exit:
  private val exitGolden = BigInt("0400000000000000", 16)

  // p3 = cmp.lt r12, r29 : s32:
  //   opcode=0x05 << 55 = 0x0280_0000_0000_0000
  //   type=S32(3) << 50 = 0x000c_0000_0000_0000
  //   cond=Olt(4) << 46 = 0x0001_0000_0000_0000
  //   pd=3 << 38        = 0x0000_00c0_0000_0000
  //   rs1=12 << 32      = 0x0000_000c_0000_0000
  //   rs2=29 << 26      = 0x0000_0000_7400_0000
  private val cmpGolden = BigInt("028d00cc74000000", 16)

  // p6 = cmp.ge r1, 0xdeadbeef : u64:
  //   opcode=0x06 << 55 = 0x0300_0000_0000_0000
  //   type=U64(0) << 50 = 0x0000_0000_0000_0000
  //   cond=Oge(3) << 46 = 0x0000_c000_0000_0000
  //   pd=6 << 38        = 0x0000_0180_0000_0000
  //   rs1=1 << 32       = 0x0000_0001_0000_0000
  //   imm=0xdeadbeef    = 0x0000_0000_dead_beef
  private val cmpiGolden = BigInt("0300c181deadbeef", 16)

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
      val invalidWords =
        invalidRoundingWords ++ reservedTypeWords ++ Seq(boolAddi, BigInt(0))

      invalidWords.foreach { word =>
        dut.io.word.poke(word.U(64.W))
        dut.clock.step()
        dut.io.out.func.expect(FuncType.None)
        dut.io.out.wbEn.expect(false.B)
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

      dut.io.word.poke(BigInt("047fffffffffffff", 16).U(64.W))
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
