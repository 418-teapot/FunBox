package funbox.core

import chisel3._
import chisel3.simulator.EphemeralSimulator._
import funbox.core.fpu._
import funbox.isa._
import org.scalatest.flatspec.AnyFlatSpec

class DecoderSpec extends AnyFlatSpec {
  // Independent golden instruction encodings verified against isa/src/instruction/spec.rs:
  // add.gpr.s32.sat r5, r12, r29:
  //   opcode=0x01 << 55 = 0x0080_0000_0000_0000
  //   type=S32(3) << 50 = 0x000c_0000_0000_0000
  //   rounding=0 << 47
  //   sat=1 << 46       = 0x0000_4000_0000_0000
  //   rd=5 << 38        = 0x0000_0140_0000_0000
  //   rs1=12 << 32      = 0x0000_000c_0000_0000
  //   rs2=29 << 26      = 0x0000_0000_7400_0000
  private val addGolden = BigInt("008c414c74000000", 16)

  // add.gpr.u64.rne r63, r1, 0xdeadbeef:
  //   opcode=0x02 << 55 = 0x0100_0000_0000_0000
  //   type=U64(0) << 50 = 0x0000_0000_0000_0000
  //   rounding=1 << 47  = 0x0000_8000_0000_0000
  //   sat=0 << 46
  //   rd=63 << 38       = 0x0000_0fc0_0000_0000
  //   rs1=1 << 32       = 0x0000_0001_0000_0000
  //   imm=0xdeadbeef    = 0x0000_0000_dead_beef
  private val addiGolden = BigInt("01008fc1deadbeef", 16)

  // @p3 load.gpr.global.s16.cg r7, [r2 - 16]:
  private val loadGolden = BigInt("0194b1c201fffff0", 16)

  // @pt store.gpr.shared.u32.wt [r4 + 64], r9:
  private val storeGolden = BigInt("022b700424000040", 16)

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
    val allFloats = Seq(
      OperandType.F32,
      OperandType.Tf32,
      OperandType.F16,
      OperandType.Bf16,
      OperandType.F8e8m0fnu,
      OperandType.F8e5m2,
      OperandType.F8e5m2fnuz,
      OperandType.F8e4m3fn,
      OperandType.F8e4m3fnuz,
      OperandType.F6e3m2fn,
      OperandType.F6e2m3fn,
      OperandType.F4e2m1fn
    )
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
    val allFloats = Seq(
      OperandType.F32,
      OperandType.Tf32,
      OperandType.F16,
      OperandType.Bf16,
      OperandType.F8e8m0fnu,
      OperandType.F8e5m2,
      OperandType.F8e5m2fnuz,
      OperandType.F8e4m3fn,
      OperandType.F8e4m3fnuz,
      OperandType.F6e3m2fn,
      OperandType.F6e2m3fn,
      OperandType.F4e2m1fn
    )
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
      dut.io.out.mem.ext.expect(true.B)
      dut.io.out.mem.offset.expect("hfffff0".U)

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
      dut.io.out.mem.offset.expect(64.U)
    }
  }
}
