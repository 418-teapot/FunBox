package funbox.mem

import chisel3._
import chisel3.simulator.EphemeralSimulator._
import funbox.isa._
import org.scalatest.flatspec.AnyFlatSpec

class SyncRamSpec extends AnyFlatSpec {
  private def resetDut(dut: SyncRam): Unit = {
    dut.io.dmem.req.valid.poke(false.B)
    dut.io.dmem.req.bits.isWrite.poke(false.B)
    dut.io.dmem.req.bits.space.poke(AddressSpace.Generic.U)
    dut.io.dmem.req.bits.addr.poke(0.U)
    dut.io.dmem.req.bits.accessWidth.poke(AccessWidth.W64.U)
    dut.io.dmem.req.bits.cache.poke(CachePolicy.Wb.U)
    dut.io.dmem.req.bits.wdata.poke(0.U)
    dut.reset.poke(true.B)
    dut.clock.step()
    dut.reset.poke(false.B)
  }

  private def writeRam(
      dut: SyncRam,
      addr: Long,
      w: Int,
      wdata: BigInt
  ): Unit = {
    dut.io.dmem.req.valid.poke(true.B)
    dut.io.dmem.req.bits.isWrite.poke(true.B)
    dut.io.dmem.req.bits.addr.poke(addr.U(64.W))
    dut.io.dmem.req.bits.accessWidth.poke(w.U)
    dut.io.dmem.req.bits.wdata.poke(wdata.U(64.W))
    dut.io.dmem.req.ready.expect(true.B)
    dut.clock.step()

    dut.io.dmem.req.valid.poke(false.B)
    dut.io.dmem.resp.valid.expect(true.B)
  }

  private def readRam(dut: SyncRam, addr: Long, w: Int): BigInt = {
    dut.io.dmem.req.valid.poke(true.B)
    dut.io.dmem.req.bits.isWrite.poke(false.B)
    dut.io.dmem.req.bits.addr.poke(addr.U(64.W))
    dut.io.dmem.req.bits.accessWidth.poke(w.U)
    dut.io.dmem.req.ready.expect(true.B)
    dut.clock.step()

    dut.io.dmem.req.valid.poke(false.B)
    dut.io.dmem.resp.valid.expect(true.B)
    dut.io.dmem.resp.bits.rdata.peek().litValue
  }

  "SyncRam" should "write and synchronously read 64-bit words and pulse resp.valid for 1 cycle" in {
    simulate(new SyncRam) { dut =>
      resetDut(dut)
      dut.io.dmem.resp.valid.expect(false.B)

      writeRam(dut, 0L, AccessWidth.W64, BigInt("8877665544332211", 16))
      dut.clock.step()
      dut.io.dmem.resp.valid.expect(false.B)

      writeRam(dut, 2040L, AccessWidth.W64, BigInt("fedcba9876543210", 16))

      assert(
        readRam(dut, 0L, AccessWidth.W64) == BigInt("8877665544332211", 16)
      )
      assert(
        readRam(dut, 2040L, AccessWidth.W64) == BigInt("fedcba9876543210", 16)
      )

      dut.clock.step()
      dut.io.dmem.resp.valid.expect(false.B)
    }
  }

  it should "preserve adjacent bytes on sub-word writes and mask high bits on sub-word reads" in {
    simulate(new SyncRam) { dut =>
      resetDut(dut)

      // Seed word at 0x10 with known pattern
      writeRam(dut, 0x10L, AccessWidth.W64, BigInt("a7a6a5a4a3a2a1a0", 16))

      // W8 write at offset 3 -> replaces byte 3 with 0x55
      writeRam(dut, 0x13L, AccessWidth.W8, BigInt("deadbeef00000055", 16))
      // W16 write at offset 4 -> replaces bytes 4..5 with 0x1234
      writeRam(dut, 0x14L, AccessWidth.W16, BigInt("cafebabe00001234", 16))
      // W8 write at offset 0 -> replaces byte 0 with 0x99
      writeRam(dut, 0x10L, AccessWidth.W8, BigInt("99", 16))

      // Full 64-bit word should be a7 a6 12 34 55 a2 a1 99
      assert(
        readRam(dut, 0x10L, AccessWidth.W64) == BigInt("a7a6123455a2a199", 16)
      )

      // Sub-word reads at various offsets
      assert(readRam(dut, 0x10L, AccessWidth.W8) == BigInt("99", 16))
      assert(readRam(dut, 0x13L, AccessWidth.W8) == BigInt("55", 16))
      assert(readRam(dut, 0x14L, AccessWidth.W16) == BigInt("1234", 16))
      assert(readRam(dut, 0x16L, AccessWidth.W16) == BigInt("a7a6", 16))
      assert(readRam(dut, 0x10L, AccessWidth.W32) == BigInt("55a2a199", 16))
      assert(readRam(dut, 0x14L, AccessWidth.W32) == BigInt("a7a61234", 16))

      // W32 write at offset 0 preserves upper 32 bits
      writeRam(dut, 0x10L, AccessWidth.W32, BigInt("ffffffff01020304", 16))
      assert(
        readRam(dut, 0x10L, AccessWidth.W64) == BigInt("a7a6123401020304", 16)
      )
    }
  }

  it should "reject non-positive or non-power-of-two depthWords" in {
    intercept[IllegalArgumentException] {
      simulate(new SyncRam(depthWords = 0)) { _ => }
    }
    intercept[IllegalArgumentException] {
      simulate(new SyncRam(depthWords = 12)) { _ => }
    }
  }
}
