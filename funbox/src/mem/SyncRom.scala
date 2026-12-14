package funbox.mem

import java.security.MessageDigest

import chisel3._
import chisel3.util._
import funbox.core.ImemPort
import funbox.isa.IsaConstants

/** Single-source Verilog ROM `ExtModule` shared by simulation and synthesis. */
private class SyncRomMem(program: Seq[BigInt], depth: Int, addrWidth: Int)
    extends ExtModule {
  val clock = IO(Input(Clock()))
  val ren = IO(Input(Bool()))
  val raddr = IO(Input(UInt(addrWidth.W)))
  val rdata = IO(Output(UInt(IsaConstants.InstrWidth.W)))

  private val modName = {
    val md = MessageDigest.getInstance("SHA-256")
    md.update(depth.toString.getBytes("UTF-8"))
    program.foreach { word =>
      md.update(f"$word%016x".getBytes("UTF-8"))
    }
    val hex = md.digest().take(6).map(b => f"${b & 0xff}%02x").mkString
    s"SyncRomMem_${depth}_$hex"
  }

  override def desiredName: String = modName

  private val initLines = (0 until depth)
    .map { idx =>
      val word = if (idx < program.length) program(idx) else BigInt(0)
      f"    mem[$idx] = 64'h$word%016x;"
    }
    .mkString("\n")

  // Keep a dummy write port on a distinct address so synthesis infers a
  // dual-port block RAM without vendor primitives.
  setInline(
    s"$modName.v",
    s"""module $modName(
       |  input             clock,
       |  input             ren,
       |  input  [${addrWidth - 1}:0] raddr,
       |  output [63:0]     rdata
       |);
       |  (* ram_style = "block" *)
       |  reg [63:0] mem [0:${depth - 1}];
       |  (* keep *) reg wen_r;
       |  reg [63:0] rdata_q;
       |  initial begin
       |    wen_r = 1'b0;
       |$initLines
       |  end
       |  always @(posedge clock) begin
       |    wen_r <= wen_r;
       |    if (wen_r) begin
       |      mem[raddr ^ ${addrWidth}'d1] <= 64'd0;
       |    end
       |    if (ren) begin
       |      rdata_q <= mem[raddr];
       |    end
       |  end
       |  assign rdata = rdata_q;
       |endmodule
       |""".stripMargin
  )
}

/** Instruction ROM slave interface with latched out-of-bounds `done` flag. */
class SyncRomIO extends Bundle {
  val imem = Flipped(new ImemPort)
  val done = Output(Bool())
}

/** 1-cycle-latency synchronous instruction ROM backed by `SyncRomMem`.
  *
  * Rejects words outside `[0, 2^64 - 1]`; deasserts `req.ready` and latches
  * `done` on unaligned or out-of-bounds instruction fetches.
  */
class SyncRom(program: Seq[BigInt]) extends Module {
  require(program.nonEmpty, "SyncRom program must not be empty")
  private val maxWord = (BigInt(1) << IsaConstants.InstrWidth) - 1
  program.zipWithIndex.foreach { case (word, idx) =>
    require(
      word >= 0 && word <= maxWord,
      s"SyncRom program word($idx) = $word must be in [0, $maxWord]"
    )
  }

  val io = IO(new SyncRomIO)

  private val depth = math.max(64, 1 << log2Ceil(program.length))
  private val addrWidth = log2Ceil(depth)
  private val mem = Module(new SyncRomMem(program, depth, addrWidth))

  private val respValidReg = RegInit(false.B)
  private val doneReg = RegInit(false.B)

  private val byteOffset = io.imem.req.bits.addr(2, 0)
  private val wordIdx = io.imem.req.bits.addr >> 3
  private val limitBytes = (program.length * IsaConstants.InstrBytes).U
  private val inBounds =
    (byteOffset === 0.U) && (io.imem.req.bits.addr < limitBytes)

  io.imem.req.ready := inBounds && !doneReg

  mem.clock := clock
  mem.ren := io.imem.req.fire
  mem.raddr := wordIdx(addrWidth - 1, 0)

  respValidReg := io.imem.req.fire
  when(io.imem.req.valid && !inBounds) {
    doneReg := true.B
  }

  io.imem.resp.valid := respValidReg
  io.imem.resp.bits := mem.rdata
  io.done := doneReg
}
