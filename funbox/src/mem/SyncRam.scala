package funbox.mem

import chisel3._
import chisel3.util._
import funbox.core.DmemPort
import funbox.isa._

/** Data RAM slave interface wrapping a `DmemPort`. */
class SyncRamIO extends Bundle {
  val dmem = Flipped(new DmemPort)
}

/** Pure-Chisel 1-cycle synchronous byte-masked RAM backing `DmemPort`.
  *
  * Stores 64-bit little-endian words as 8 byte lanes in `SyncReadMem` so
  * synthesis infers on-chip BSRAMs with byte-write enables.
  */
class SyncRam(val depthWords: Int = 256) extends Module {
  require(
    depthWords > 0 && isPow2(depthWords),
    s"SyncRam depthWords ($depthWords) must be a positive power of two"
  )

  val io = IO(new SyncRamIO)

  private val mem = SyncReadMem(depthWords, Vec(8, UInt(8.W)))
  private val addrWidth = log2Ceil(depthWords)
  private val byteOff = io.dmem.req.bits.addr(2, 0)
  private val wordIdx =
    if (addrWidth == 0) 0.U
    else io.dmem.req.bits.addr(addrWidth + 2, 3)

  io.dmem.req.ready := true.B

  private val baseMask = MuxLookup(io.dmem.req.bits.accessWidth, "hff".U(8.W))(
    Seq(
      AccessWidth.W8.U -> "h01".U(8.W),
      AccessWidth.W16.U -> "h03".U(8.W),
      AccessWidth.W32.U -> "h0f".U(8.W),
      AccessWidth.W64.U -> "hff".U(8.W)
    )
  )
  private val byteMask = (baseMask << byteOff)(7, 0)
  private val maskVec = VecInit((0 until 8).map(i => byteMask(i)))
  private val shiftedWdata =
    (io.dmem.req.bits.wdata << Cat(byteOff, 0.U(3.W)))(63, 0)
  private val wdataVec =
    VecInit((0 until 8).map(i => shiftedWdata(8 * i + 7, 8 * i)))

  when(io.dmem.req.fire && io.dmem.req.bits.isWrite) {
    mem.write(wordIdx, wdataVec, maskVec)
  }

  // Keep read and write addresses distinct so synthesis maps SyncRam to SDPX9B.
  private val readEn = io.dmem.req.fire && !io.dmem.req.bits.isWrite
  private val raddrReg = RegEnable(wordIdx, 0.U, readEn)
  private val effRaddr = Mux(readEn, wordIdx, raddrReg)
  private val rdataVec = mem.read(effRaddr)

  private val respValidReg = RegNext(io.dmem.req.fire, false.B)
  private val isWriteRespReg =
    RegEnable(io.dmem.req.bits.isWrite, false.B, io.dmem.req.fire)
  private val byteOffReg = RegEnable(byteOff, 0.U, io.dmem.req.fire)
  private val widthReg =
    RegEnable(io.dmem.req.bits.accessWidth, 0.U, io.dmem.req.fire)

  private val rawWord = Cat(rdataVec.reverse)
  private val shiftedRdata = rawWord >> Cat(byteOffReg, 0.U(3.W))
  private val maskedRdata = MuxLookup(widthReg, shiftedRdata)(
    Seq(
      AccessWidth.W8.U -> Cat(0.U(56.W), shiftedRdata(7, 0)),
      AccessWidth.W16.U -> Cat(0.U(48.W), shiftedRdata(15, 0)),
      AccessWidth.W32.U -> Cat(0.U(32.W), shiftedRdata(31, 0)),
      AccessWidth.W64.U -> shiftedRdata
    )
  )

  io.dmem.resp.valid := respValidReg
  io.dmem.resp.bits.rdata := Mux(isWriteRespReg, 0.U, maskedRdata)
}
