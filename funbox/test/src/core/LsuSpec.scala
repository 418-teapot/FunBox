package funbox.core

import chisel3._
import chisel3.simulator.EphemeralSimulator._
import funbox.isa._
import org.scalatest.flatspec.AnyFlatSpec

class LsuSpec extends AnyFlatSpec {
  "Lsu" should "compute 64-bit effective address with sign-extended 24-bit offset" in {
    val cases = Seq(
      // (base, 24-bit offset bits, expected effAddr)
      (BigInt("1000", 16), BigInt("000040", 16), BigInt("1040", 16)),
      (BigInt("1000", 16), BigInt("ffffff", 16), BigInt("0fff", 16)),
      (BigInt("1000", 16), BigInt("fffff0", 16), BigInt("0ff0", 16)),
      (
        BigInt("100000000", 16),
        BigInt("800000", 16),
        BigInt("ff800000", 16)
      ), // -8388608
      (
        BigInt("100000000", 16),
        BigInt("7fffff", 16),
        BigInt("1007fffff", 16)
      ), // +8388607
      (BigInt("ffffffffffffffff", 16), BigInt("000001", 16), BigInt(0))
    )

    simulate(new Lsu) { dut =>
      dut.io.rs2Data.poke(0.U)
      dut.io.accessWidth.poke(AccessWidth.W64.U)
      dut.io.ext.poke(false.B)
      dut.io.rdata.poke(0.U)

      cases.foreach { case (base, offset, expected) =>
        dut.io.baseData.poke(base.U(64.W))
        dut.io.offset.poke(offset.U(24.W))
        dut.clock.step()
        dut.io.effAddr.expect(expected.U(64.W))
      }
    }
  }

  it should "truncate storeData by accessWidth and zero-extend to 64 bits" in {
    val src = BigInt("1122334455667788", 16)
    val cases = Seq(
      (AccessWidth.W8, BigInt("88", 16)),
      (AccessWidth.W16, BigInt("7788", 16)),
      (AccessWidth.W32, BigInt("55667788", 16)),
      (AccessWidth.W64, BigInt("1122334455667788", 16))
    )

    simulate(new Lsu) { dut =>
      dut.io.baseData.poke(0.U)
      dut.io.offset.poke(0.U)
      dut.io.ext.poke(false.B)
      dut.io.rdata.poke(0.U)
      dut.io.rs2Data.poke(src.U(64.W))

      cases.foreach { case (w, expected) =>
        dut.io.accessWidth.poke(w.U)
        dut.clock.step()
        dut.io.storeData.expect(expected.U(64.W))
      }
    }
  }

  it should "produce raw masked loadRaw and zero/sign-extended loadData" in {
    val cases = Seq(
      // (width, ext, rdata, expectedRaw, expectedData)
      (
        AccessWidth.W8,
        Extension.Zero,
        BigInt("deadbeefcafeba80", 16),
        BigInt("80", 16),
        BigInt("80", 16)
      ),
      (
        AccessWidth.W8,
        Extension.Sign,
        BigInt("deadbeefcafeba80", 16),
        BigInt("80", 16),
        BigInt("ffffffffffffff80", 16)
      ),
      (
        AccessWidth.W8,
        Extension.Sign,
        BigInt("ffffffffffffff7f", 16),
        BigInt("7f", 16),
        BigInt("7f", 16)
      ),
      (
        AccessWidth.W16,
        Extension.Zero,
        BigInt("123456789abc8001", 16),
        BigInt("8001", 16),
        BigInt("8001", 16)
      ),
      (
        AccessWidth.W16,
        Extension.Sign,
        BigInt("123456789abc8001", 16),
        BigInt("8001", 16),
        BigInt("ffffffffffff8001", 16)
      ),
      (
        AccessWidth.W16,
        Extension.Sign,
        BigInt("ffffffffffff7fff", 16),
        BigInt("7fff", 16),
        BigInt("7fff", 16)
      ),
      (
        AccessWidth.W32,
        Extension.Zero,
        BigInt("feedface80000002", 16),
        BigInt("80000002", 16),
        BigInt("80000002", 16)
      ),
      (
        AccessWidth.W32,
        Extension.Sign,
        BigInt("feedface80000002", 16),
        BigInt("80000002", 16),
        BigInt("ffffffff80000002", 16)
      ),
      (
        AccessWidth.W32,
        Extension.Sign,
        BigInt("ffffffff7fffffff", 16),
        BigInt("7fffffff", 16),
        BigInt("7fffffff", 16)
      ),
      (
        AccessWidth.W64,
        Extension.Zero,
        BigInt("80ff00ff12345678", 16),
        BigInt("80ff00ff12345678", 16),
        BigInt("80ff00ff12345678", 16)
      ),
      (
        AccessWidth.W64,
        Extension.Sign,
        BigInt("80ff00ff12345678", 16),
        BigInt("80ff00ff12345678", 16),
        BigInt("80ff00ff12345678", 16)
      )
    )

    simulate(new Lsu) { dut =>
      dut.io.baseData.poke(0.U)
      dut.io.rs2Data.poke(0.U)
      dut.io.offset.poke(0.U)

      cases.foreach { case (w, ext, rdata, expRaw, expData) =>
        dut.io.accessWidth.poke(w.U)
        dut.io.ext.poke((ext == Extension.Sign).B)
        dut.io.rdata.poke(rdata.U(64.W))
        dut.clock.step()
        dut.io.loadRaw.expect(expRaw.U(64.W))
        dut.io.loadData.expect(expData.U(64.W))
      }
    }
  }
}
