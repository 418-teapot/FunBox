package funbox

import java.nio.charset.StandardCharsets
import java.nio.file.{Files, Path, Paths}

import _root_.circt.stage.ChiselStage
import chisel3._
import chisel3.util._
import funbox.core.Core
import funbox.isa._
import funbox.mem.{SyncRam, SyncRom}

/** Clock frequency input (Hz) for LED blink timing and self-test status LED. */
class FunBoxIO extends Bundle {
  val clockFrequencyHz = Input(UInt(32.W))
  val led = Output(Bool())
}

/** Self-testing SoC pairing `Core` with `SyncRom` and `SyncRam`.
  *
  * Blinks `io.led` at 1 Hz once `rom.io.done` asserts, all `program.length`
  * instructions have retired, and the last `r31` writeback matches
  * `expectedR31`.
  */
class FunBox(program: Seq[BigInt], expectedR31: BigInt) extends Module {
  require(program.nonEmpty, "FunBox program must not be empty")
  val io = IO(new FunBoxIO)

  private val core = Module(new Core)
  private val rom = Module(new SyncRom(program))
  private val ram = Module(new SyncRam)
  core.io.imem <> rom.io.imem
  core.io.dmem <> ram.io.dmem

  private val stepCount = RegInit(0.U(log2Ceil(program.length + 1).W))
  private val resultReg = RegInit(0.U(IsaConstants.Xlen.W))

  when(core.io.retire.valid) {
    stepCount := stepCount + 1.U
    when(core.io.retire.wbValid && (core.io.retire.wbAddr === 31.U)) {
      resultReg := core.io.retire.wbData
    }
  }

  private val selfTestPassed =
    rom.io.done &&
      (stepCount === program.length.U) &&
      (resultReg === expectedR31.U(IsaConstants.Xlen.W))

  private val halfPeriod = io.clockFrequencyHz >> 1
  private val counter = RegInit(0.U(io.clockFrequencyHz.getWidth.W))
  private val ledReg = RegInit(false.B)
  private val nextCounter = counter + 1.U

  when(!selfTestPassed) {
    counter := 0.U
    ledReg := false.B
  }.elsewhen(nextCounter === halfPeriod) {
    counter := 0.U
    ledReg := !ledReg
  }.otherwise {
    counter := nextCounter
  }

  io.led := ledReg
}

/** Shared SystemVerilog emission helper and firtool options. */
private object VerilogEmitter {
  private val firtoolOpts = Array(
    "--disable-layers=Verification",
    "--lowering-options=" +
      "disallowLocalVariables,disallowPackedArrays,disallowPortDeclSharing"
  )

  def emit(outDir: Path, fileName: String)(gen: => RawModule): Unit = {
    Files.createDirectories(outDir)
    val sv = ChiselStage.emitSystemVerilog(gen, firtoolOpts = firtoolOpts)
    val outPath = outDir.resolve(fileName)
    Files.writeString(outPath, sv)
    println(s"Verilog written to $outPath")
  }
}

/** CLI entry point emitting `FunBox.sv` from a program binary and trace. */
object FunBoxMain {
  def readProgram(path: Path): Seq[BigInt] = {
    val bytes = Files.readAllBytes(path)
    require(
      bytes.nonEmpty && (bytes.length % IsaConstants.InstrBytes == 0),
      s"Program binary $path must be a non-empty multiple of ${IsaConstants.InstrBytes} bytes"
    )
    bytes
      .grouped(IsaConstants.InstrBytes)
      .map(chunk => BigInt(1, chunk.reverse))
      .toSeq
  }

  def readExpectedR31(tracePath: Path): BigInt = {
    val lines = Files.readAllLines(tracePath, StandardCharsets.UTF_8)
    var finalLine: Option[String] = None
    val iter = lines.iterator()
    while (iter.hasNext) {
      val line = iter.next().trim
      if (line.nonEmpty) {
        finalLine = Some(line)
      }
    }

    val line = finalLine.getOrElse(
      throw new IllegalArgumentException(s"Empty trace file: $tracePath")
    )
    require(
      line.contains("\"kind\":\"final\""),
      s"Last line of $tracePath is not a final trace record"
    )

    val regsArrayPattern = "\"regs\"\\s*:\\s*\\[([^\\]]+)\\]".r
    val regsBody = regsArrayPattern
      .findFirstMatchIn(line)
      .map(_.group(1))
      .getOrElse(
        throw new IllegalArgumentException(
          s"Missing regs array in final trace line of $tracePath"
        )
      )

    val hexPattern = "\"([0-9a-fA-F]{16})\"".r
    val regs = hexPattern.findAllMatchIn(regsBody).map(_.group(1)).toSeq
    require(
      regs.length == IsaConstants.GprCount,
      s"Expected ${IsaConstants.GprCount} registers in $tracePath, got ${regs.length}"
    )

    BigInt(regs(31), 16)
  }

  def main(args: Array[String]): Unit = {
    require(
      args.length == 3,
      "Usage: FunBoxMain <output-directory> <program.bin> <trace.jsonl>"
    )
    val outDir = Paths.get(args(0))
    val program = readProgram(Paths.get(args(1)))
    val expectedR31 = readExpectedR31(Paths.get(args(2)))

    VerilogEmitter.emit(outDir, "FunBox.sv")(
      new FunBox(program, expectedR31)
    )
  }
}

/** CLI entry point emitting standalone `Core.sv` without embedded ROM/RAM. */
object CoreMain {
  def main(args: Array[String]): Unit = {
    require(args.length == 1, "Usage: CoreMain <output-directory>")
    val outDir = Paths.get(args(0))
    VerilogEmitter.emit(outDir, "Core.sv")(new Core)
  }
}
