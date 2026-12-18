package funbox

import java.nio.file.{Files, Path, Paths}

import _root_.circt.stage.ChiselStage
import chisel3._
import funbox.core.Core
import funbox.uart.UartBridge

/** External UART and baud configuration ports for `FunBox`. */
class FunBoxIO extends Bundle {
  val baudCycles = Input(UInt(16.W))
  val uartRx = Input(Bool())
  val uartTx = Output(Bool())
}

/** UART-bridged SoC connecting `UartBridge` to `Core`. */
class FunBox extends Module {
  val io = IO(new FunBoxIO)

  private val bridge = Module(new UartBridge)
  private val core =
    withReset(reset.asBool || bridge.io.coreReset) { Module(new Core) }

  bridge.io.baudCycles := io.baudCycles
  bridge.io.uartRx := io.uartRx
  io.uartTx := bridge.io.uartTx

  core.io.imem <> bridge.io.imem
  core.io.dmem <> bridge.io.dmem
  bridge.io.retire := core.io.retire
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

  def emitSplit(outDir: Path)(gen: => RawModule): Unit = {
    Files.createDirectories(outDir)
    val stream = Files.list(outDir)
    try {
      stream.forEach { p =>
        val name = p.getFileName.toString
        if (
          Files.isRegularFile(p) &&
          (name.endsWith(".sv") || name.endsWith(".v") || name == "filelist.f")
        ) {
          Files.delete(p)
        }
      }
    } finally {
      stream.close()
    }
    ChiselStage.emitSystemVerilogFile(
      gen,
      args = Array("--target-dir", outDir.toString),
      firtoolOpts = firtoolOpts :+ "--split-verilog"
    )
    println(s"Split Verilog written to $outDir")
  }
}

/** CLI entry point emitting `FunBox.sv`. */
object FunBoxMain {
  def main(args: Array[String]): Unit = {
    require(args.length == 1, "Usage: FunBoxMain <output-directory>")
    val outDir = Paths.get(args(0))
    VerilogEmitter.emit(outDir, "FunBox.sv")(new FunBox)
  }
}

/** CLI entry point emitting split `Core.sv` and submodule files. */
object CoreMain {
  def main(args: Array[String]): Unit = {
    require(args.length == 1, "Usage: CoreMain <output-directory>")
    val outDir = Paths.get(args(0))
    VerilogEmitter.emitSplit(outDir)(new Core)
  }
}
