//! `fun-loader`: UART host loader and lockstep comparator for `FunBox`.

use std::fs;
use std::io::{self, Write};
use std::process::ExitCode;

use isa::{Instruction, bytecode};
use iss::cli::{collect_dumps, load_memory, write_dumps};
use iss::memory::Memory;
use iss::trace::serialize_jsonl;
use loader::args::{Command, ProgramOptions};
use loader::protocol::Client;
use loader::runner::{diff_program, run_program};
use loader::transport::SerialTransport;

fn main() -> ExitCode {
    match execute() {
        Ok(()) => ExitCode::SUCCESS,
        Err(report) => {
            let _ = writeln!(io::stderr(), "fun-loader: {report}");
            ExitCode::FAILURE
        }
    }
}

fn load_program(
    program: &ProgramOptions,
) -> Result<(Vec<Instruction>, Memory), String> {
    let memory = load_memory(&program.memory)?;
    let bytes = fs::read(&program.input).map_err(|error| {
        format!("cannot read {}: {error}", program.input.display())
    })?;
    let instructions = bytecode::decode(&bytes)
        .map_err(|error| format!("{}: {error}", program.input.display()))?;
    Ok((instructions, memory))
}

fn execute() -> Result<(), String> {
    match loader::args::read()? {
        Command::Ping { serial } => {
            let transport = SerialTransport::open(&serial.port, serial.baud)?;
            let mut client = Client::new(transport);
            let version = client.ping()?;
            let _ = writeln!(io::stdout(), "pong: protocol v{version}");
        }
        Command::Run { program, output } => {
            let (instructions, memory) = load_program(&program)?;
            let transport = SerialTransport::open(
                &program.serial.port,
                program.serial.baud,
            )?;
            let mut client = Client::new(transport);
            let result = run_program(&mut client, &instructions, memory)?;
            let text = serialize_jsonl(&result.trace)?;
            let dump_outputs = collect_dumps(&result.memory, &program.dumps)?;

            fs::write(&output, &text).map_err(|error| {
                format!("cannot write {}: {error}", output.display())
            })?;
            write_dumps(dump_outputs)?;
        }
        Command::Diff { program } => {
            let (instructions, memory) = load_program(&program)?;
            let transport = SerialTransport::open(
                &program.serial.port,
                program.serial.baud,
            )?;
            let mut client = Client::new(transport);
            let result = diff_program(&mut client, &instructions, memory)?;
            let dump_outputs = collect_dumps(&result.memory, &program.dumps)?;
            write_dumps(dump_outputs)?;
        }
    }

    Ok(())
}
