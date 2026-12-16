//! Build script for `emu` to track changes to the generated `Core.sv` RTL.

fn main() {
    println!("cargo:rerun-if-changed=../out/funbox/coreVerilog.dest/Core.sv");
}
