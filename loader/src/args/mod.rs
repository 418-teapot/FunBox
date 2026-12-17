//! Command-line argument parsing for `fun-loader`.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

pub use iss::cli::{DumpRegionArg, MemoryRegionArg};
use iss::cli::{parse_dump, parse_memory, parse_u64};

use crate::transport::DEFAULT_BAUD_RATE;

/// Serial connection options shared by all `fun-loader` subcommands.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SerialOptions {
    /// Serial device path (e.g. `/dev/ttyUSB0`).
    pub port: String,
    /// UART baud rate.
    pub baud: u32,
}

/// Execution options shared by `run` and `diff`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProgramOptions {
    /// Input flat binary program path.
    pub input: PathBuf,
    /// Serial port configuration.
    pub serial: SerialOptions,
    /// Initial memory regions to load.
    pub memory: Vec<MemoryRegionArg>,
    /// Memory regions to dump after execution.
    pub dumps: Vec<DumpRegionArg>,
}

/// Parsed `fun-loader` subcommand and options.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Command {
    /// Check UART link connectivity and protocol version.
    Ping {
        /// Serial port configuration.
        serial: SerialOptions,
    },
    /// Execute a program on FPGA and emit a JSONL trace matching `fun-iss`.
    Run {
        /// Shared program and serial options.
        program: ProgramOptions,
        /// Output JSONL trace path.
        output: PathBuf,
    },
    /// Execute a program on FPGA in lockstep against `iss::run::Runner`.
    Diff {
        /// Shared program and serial options.
        program: ProgramOptions,
    },
}

const PING_USAGE: &str = "usage: fun-loader ping --port <dev> [--baud 115200]";
const RUN_USAGE: &str = "usage: fun-loader run <input.bin> --port <dev> [--baud 115200] [--mem space:address=file]... [--dump-mem space:address:size=file]... -o <trace.jsonl>";
const DIFF_USAGE: &str = "usage: fun-loader diff <input.bin> --port <dev> [--baud 115200] [--mem space:address=file]... [--dump-mem space:address:size=file]...";
const TOP_USAGE: &str = "usage: fun-loader <ping|run|diff> ...";

#[derive(Clone, Copy, Eq, PartialEq)]
enum Subcommand {
    Ping,
    Run,
    Diff,
}

impl Subcommand {
    const fn usage(self) -> &'static str {
        match self {
            Self::Ping => PING_USAGE,
            Self::Run => RUN_USAGE,
            Self::Diff => DIFF_USAGE,
        }
    }
}

struct RawArgs {
    input: Option<PathBuf>,
    output: Option<PathBuf>,
    port: Option<String>,
    baud: Option<u32>,
    memory: Vec<MemoryRegionArg>,
    dumps: Vec<DumpRegionArg>,
}

impl RawArgs {
    const fn new() -> Self {
        Self {
            input: None,
            output: None,
            port: None,
            baud: None,
            memory: Vec::new(),
            dumps: Vec::new(),
        }
    }

    fn apply_option<I, S>(
        &mut self,
        arg: &OsStr,
        iter: &mut I,
        kind: Subcommand,
    ) -> Result<(), String>
    where
        I: Iterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let usage = kind.usage();
        if arg == "--port" {
            let val = iter.next().ok_or_else(|| usage.to_owned())?;
            if self.port.replace(parse_port(val.as_ref())?).is_some() {
                return Err("the command takes one --port device".to_owned());
            }
        } else if arg == "--baud" {
            let val = iter.next().ok_or_else(|| usage.to_owned())?;
            if self.baud.replace(parse_baud(val.as_ref())?).is_some() {
                return Err("the command takes one --baud rate".to_owned());
            }
        } else if arg == "-o" {
            if kind != Subcommand::Run {
                return Err(format!("unknown option \"-o\"\n{usage}"));
            }
            let path = iter.next().ok_or_else(|| usage.to_owned())?;
            if self.output.replace(PathBuf::from(path.as_ref())).is_some() {
                return Err("the command takes one output file".to_owned());
            }
        } else if arg == "--mem" {
            if kind == Subcommand::Ping {
                return Err(format!("unknown option \"--mem\"\n{usage}"));
            }
            let spec = iter.next().ok_or_else(|| usage.to_owned())?;
            self.memory.push(parse_memory(spec.as_ref())?);
        } else if arg == "--dump-mem" {
            if kind == Subcommand::Ping {
                return Err(format!("unknown option \"--dump-mem\"\n{usage}"));
            }
            let spec = iter.next().ok_or_else(|| usage.to_owned())?;
            self.dumps.push(parse_dump(spec.as_ref())?);
        } else if arg.to_str().is_some_and(|text| text.starts_with('-')) {
            return Err(format!("unknown option {}\n{usage}", arg.display()));
        } else if kind == Subcommand::Ping {
            return Err(format!(
                "unexpected argument {}\n{usage}",
                arg.display()
            ));
        } else if self.input.replace(PathBuf::from(arg)).is_some() {
            return Err("the command takes one input file".to_owned());
        }
        Ok(())
    }

    fn finish(self, kind: Subcommand) -> Result<Command, String> {
        let usage = kind.usage();
        let port = self.port.ok_or_else(|| usage.to_owned())?;
        let serial = SerialOptions {
            port,
            baud: self.baud.unwrap_or(DEFAULT_BAUD_RATE),
        };
        match kind {
            Subcommand::Ping => Ok(Command::Ping { serial }),
            Subcommand::Run => {
                let input = self.input.ok_or_else(|| usage.to_owned())?;
                let output = self.output.ok_or_else(|| usage.to_owned())?;
                Ok(Command::Run {
                    program: ProgramOptions {
                        input,
                        serial,
                        memory: self.memory,
                        dumps: self.dumps,
                    },
                    output,
                })
            }
            Subcommand::Diff => {
                let input = self.input.ok_or_else(|| usage.to_owned())?;
                Ok(Command::Diff {
                    program: ProgramOptions {
                        input,
                        serial,
                        memory: self.memory,
                        dumps: self.dumps,
                    },
                })
            }
        }
    }
}

/// Parses `fun-loader` CLI arguments from an iterator of OS strings (excluding argv[0]).
///
/// # Errors
///
/// Returns a human-readable usage/argument error string on invalid input.
pub fn parse_from<I, S>(arguments: I) -> Result<Command, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut iter = arguments.into_iter();
    let Some(subcommand) = iter.next() else {
        return Err(TOP_USAGE.to_owned());
    };
    let subcommand = subcommand.as_ref();
    let kind = if subcommand == "ping" {
        Subcommand::Ping
    } else if subcommand == "run" {
        Subcommand::Run
    } else if subcommand == "diff" {
        Subcommand::Diff
    } else {
        return Err(format!(
            "unknown subcommand {}\n{TOP_USAGE}",
            subcommand.display()
        ));
    };

    let mut raw = RawArgs::new();
    while let Some(argument) = iter.next() {
        raw.apply_option(argument.as_ref(), &mut iter, kind)?;
    }
    raw.finish(kind)
}

fn parse_port(value: &OsStr) -> Result<String, String> {
    let Some(text) = value.to_str() else {
        return Err(format!("invalid --port device path {}", value.display()));
    };
    if text.is_empty() {
        return Err("--port device path cannot be empty".to_owned());
    }
    Ok(text.to_owned())
}

fn parse_baud(value: &OsStr) -> Result<u32, String> {
    let Some(text) = value.to_str() else {
        return Err(format!("invalid --baud value {}", value.display()));
    };
    let parsed = parse_u64(text)
        .and_then(|num| u32::try_from(num).ok())
        .ok_or_else(|| format!("invalid --baud value {text:?}"))?;
    if parsed == 0 {
        return Err("--baud must be greater than zero".to_owned());
    }
    Ok(parsed)
}

/// Reads CLI arguments from `std::env::args_os()`.
///
/// # Errors
///
/// Returns a human-readable usage/argument error string on invalid input.
pub fn read() -> Result<Command, String> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    parse_from(args)
}
