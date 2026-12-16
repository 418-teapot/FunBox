package funbox

import java.nio.charset.StandardCharsets
import java.nio.file.{Files, Path}

import chisel3._
import chisel3.simulator.EphemeralSimulator._
import funbox.isa._
import org.scalatest.flatspec.AnyFlatSpec

class FunBoxSpec extends AnyFlatSpec {
  private def withTempFile[T](prefix: String, suffix: String)(
      f: Path => T
  ): T = {
    val tmp = Files.createTempFile(prefix, suffix)
    try {
      f(tmp)
    } finally {
      Files.deleteIfExists(tmp)
    }
  }

  private val sampleProgram = Seq(
    Encoding.encodeAddi(OperandType.U64, rd = 1, rs1 = 0, imm = 0x7fffffffL),
    Encoding.encodeAddi(OperandType.S64, rd = 2, rs1 = 0, imm = 0xffffffffL),
    Encoding
      .encodeAddi(OperandType.S8, sat = true, rd = 3, rs1 = 0, imm = 0x7fL),
    Encoding.encodeAddi(OperandType.S8, sat = true, rd = 4, rs1 = 3, imm = 1L),
    Encoding.encodeAdd(OperandType.U64, rd = 31, rs1 = 1, rs2 = 2),
    Encoding.encodeAdd(OperandType.U64, rd = 31, rs1 = 31, rs2 = 4)
  )
  // r1 = 0x7fff_ffff, r2 = -1, r1 + r2 = 0x7fff_fffe, r4 = 0x7f -> 0x8000_007d
  private val sampleExpectedR31 = BigInt("000000008000007d", 16)

  "FunBox" should "keep io.led off during self-test and blink after passing" in {
    simulate(new FunBox(sampleProgram, sampleExpectedR31)) { dut =>
      dut.io.clockFrequencyHz.poke(2.U)
      dut.reset.poke(true.B)
      dut.clock.step()
      dut.reset.poke(false.B)

      // 6 instructions * 4 cycles = 24 cycles; io.led must remain off while executing
      for (_ <- 0 until 10) {
        dut.io.led.expect(false.B)
        dut.clock.step()
      }

      var sawLedHigh = false
      var cycles = 0
      while (!sawLedHigh && cycles < 50) {
        if (dut.io.led.peek().litToBoolean) {
          sawLedHigh = true
        } else {
          dut.clock.step()
          cycles += 1
        }
      }
      assert(sawLedHigh, "io.led never turned on after self-test")

      // At 2 Hz, io.led flips every cycle once self-test has passed
      Seq(true, false, true, false, true, false).foreach { expected =>
        dut.io.led.expect(expected.B)
        dut.clock.step()
      }
    }
  }

  it should "keep io.led off if final r31 does not match expectedR31" in {
    simulate(new FunBox(sampleProgram, sampleExpectedR31 + 1)) { dut =>
      dut.io.clockFrequencyHz.poke(2.U)
      dut.reset.poke(true.B)
      dut.clock.step()
      dut.reset.poke(false.B)

      for (_ <- 0 until 50) {
        dut.io.led.expect(false.B)
        dut.clock.step()
      }
    }
  }

  it should "execute store and load self-test with SyncRam and blink io.led" in {
    val lsuProgram = Seq(
      Encoding.encodeAddi(OperandType.U64, rd = 1, rs1 = 0, imm = 0x100L),
      Encoding
        .encodeAddi(OperandType.U64, rd = 2, rs1 = 0, imm = 0x80ff807fL),
      Encoding.encodeStore(
        width = AccessWidth.W64,
        base = 1,
        rs = 2,
        offset = 0
      ),
      Encoding.encodeStore(
        width = AccessWidth.W32,
        pred = 0,
        base = 1,
        rs = 0,
        offset = 0
      ),
      Encoding.encodeLoad(
        width = AccessWidth.W8,
        rd = 3,
        base = 1,
        ext = Extension.Sign,
        offset = 1
      ),
      Encoding.encodeLoad(
        width = AccessWidth.W16,
        rd = 4,
        base = 1,
        ext = Extension.Zero,
        offset = 0
      ),
      Encoding.encodeLoad(
        width = AccessWidth.W32,
        rd = 5,
        base = 1,
        ext = Extension.Sign,
        offset = 0
      ),
      Encoding.encodeLoad(
        width = AccessWidth.W8,
        rd = 0,
        base = 1,
        ext = Extension.Zero,
        offset = 0
      ),
      Encoding.encodeAddi(OperandType.U64, rd = 7, rs1 = 0, imm = 0x108L),
      Encoding.encodeLoad(
        width = AccessWidth.W8,
        rd = 6,
        base = 7,
        ext = Extension.Zero,
        offset = -8
      ),
      Encoding.encodeAdd(OperandType.U64, rd = 31, rs1 = 3, rs2 = 4),
      Encoding.encodeAdd(OperandType.U64, rd = 31, rs1 = 31, rs2 = 5),
      Encoding.encodeAdd(OperandType.U64, rd = 31, rs1 = 31, rs2 = 6),
      Encoding.encodeAdd(OperandType.U64, rd = 31, rs1 = 31, rs2 = 0)
    )
    val expectedR31 = BigInt("ffffffff810000fd", 16)

    simulate(new FunBox(lsuProgram, expectedR31)) { dut =>
      dut.io.clockFrequencyHz.poke(2.U)
      dut.reset.poke(true.B)
      dut.clock.step()
      dut.reset.poke(false.B)

      var sawLedHigh = false
      var cycles = 0
      while (!sawLedHigh && cycles < 120) {
        if (dut.io.led.peek().litToBoolean) {
          sawLedHigh = true
        } else {
          dut.clock.step()
          cycles += 1
        }
      }
      assert(sawLedHigh, "io.led never turned on after LSU self-test")

      Seq(true, false, true, false).foreach { expected =>
        dut.io.led.expect(expected.B)
        dut.clock.step()
      }
    }
  }

  "FunBoxMain.readProgram" should "decode little-endian 8-byte words as unsigned 64-bit BigInts" in {
    withTempFile("funbox-prog", ".bin") { path =>
      // Word 0: 0x8000_0000_0000_0001 (bit 63 = 1)
      // Word 1: 0x0123_4567_89ab_cdef
      val bytes = Array[Byte](
        0x01.toByte,
        0x00.toByte,
        0x00.toByte,
        0x00.toByte,
        0x00.toByte,
        0x00.toByte,
        0x00.toByte,
        0x80.toByte,
        0xef.toByte,
        0xcd.toByte,
        0xab.toByte,
        0x89.toByte,
        0x67.toByte,
        0x45.toByte,
        0x23.toByte,
        0x01.toByte
      )
      Files.write(path, bytes)
      val words = FunBoxMain.readProgram(path)
      assert(
        words == Seq(
          BigInt("8000000000000001", 16),
          BigInt("0123456789abcdef", 16)
        )
      )
    }
  }

  it should "reject empty or non-8-byte-multiple program binaries" in {
    withTempFile("funbox-empty", ".bin") { path =>
      Files.write(path, Array.emptyByteArray)
      intercept[IllegalArgumentException] {
        FunBoxMain.readProgram(path)
      }
    }

    withTempFile("funbox-trunc", ".bin") { path =>
      Files.write(path, Array[Byte](1, 2, 3, 4, 5))
      intercept[IllegalArgumentException] {
        FunBoxMain.readProgram(path)
      }
    }
  }

  "FunBoxMain.readExpectedR31" should "extract unsigned 64-bit regs[31] from final trace line" in {
    withTempFile("funbox-trace", ".jsonl") { path =>
      val regs = (0 until 64)
        .map { i =>
          if (i == 31) "\"fedcba9876543210\"" else "\"0000000000000000\""
        }
        .mkString(",")
      val content =
        s"""{"kind":"step","step":0,"offset":0,"pc":"0000000000000000","word":"0100004000000005","asm":"addi.gpr.u64 r1, r0, 0x00000005","writes":{"r1":"0000000000000005"},"memory":[]}
           |{"kind":"final","pc":"0000000000000008","preds":[false,false,false,false,false,false,false,true],"regs":[$regs]}
           |""".stripMargin
      Files.writeString(path, content, StandardCharsets.UTF_8)

      val r31 = FunBoxMain.readExpectedR31(path)
      assert(r31 == BigInt("fedcba9876543210", 16))
    }
  }

  it should "reject empty trace files or traces whose last line is not final" in {
    withTempFile("funbox-empty-trace", ".jsonl") { path =>
      Files.writeString(path, "", StandardCharsets.UTF_8)
      intercept[IllegalArgumentException] {
        FunBoxMain.readExpectedR31(path)
      }
    }

    withTempFile("funbox-nofinal-trace", ".jsonl") { path =>
      val stepOnly =
        """{"kind":"step","step":0,"offset":0,"pc":"0000000000000000","word":"0100004000000005","asm":"addi.gpr.u64 r1, r0, 0x00000005","writes":{"r1":"0000000000000005"},"memory":[]}""" + "\n"
      Files.writeString(path, stepOnly, StandardCharsets.UTF_8)
      intercept[IllegalArgumentException] {
        FunBoxMain.readExpectedR31(path)
      }
    }
  }
}
