//! Command-line argument parsing for `fun-emu`.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

pub use iss::cli::{DumpRegionArg, MemoryRegionArg};
use iss::cli::{parse_dump, parse_memory, parse_u64};

/// Simulation options shared by `run` and `diff`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SimOptions {
    /// Input flat binary program path.
    pub input: PathBuf,
    /// Initial memory regions to load.
    pub memory: Vec<MemoryRegionArg>,
    /// Memory regions to dump after simulation.
    pub dumps: Vec<DumpRegionArg>,
    /// Optional VCD waveform output path.
    pub vcd: Option<PathBuf>,
    /// Handshake/response delay in cycles applied to `imem` and `dmem`.
    pub delay: usize,
    /// Optional cycle limit before aborting simulation.
    pub max_cycles: Option<usize>,
}

/// Parsed `fun-emu` subcommand and options.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Command {
    /// Run RTL and emit a JSONL trace file matching `fun-iss`.
    Run {
        /// Shared simulation options.
        sim: SimOptions,
        /// Output JSONL trace path.
        output: PathBuf,
    },
    /// Run RTL in lockstep against `iss::run::Runner`.
    Diff {
        /// Shared simulation options.
        sim: SimOptions,
    },
}

const RUN_USAGE: &str = "usage: fun-emu run input.bin [--mem space:address=file]... [--dump-mem space:address:size=file]... [--vcd path.vcd] [--delay N] [--max-cycles N] -o trace.jsonl";
const DIFF_USAGE: &str = "usage: fun-emu diff input.bin [--mem space:address=file]... [--dump-mem space:address:size=file]... [--vcd path.vcd] [--delay N] [--max-cycles N]";
const TOP_USAGE: &str = "usage: fun-emu <run|diff> ...";

/// Parses `fun-emu` CLI arguments from an iterator of OS strings (excluding argv[0]).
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
    let (is_run, usage) = if subcommand == "run" {
        (true, RUN_USAGE)
    } else if subcommand == "diff" {
        (false, DIFF_USAGE)
    } else {
        return Err(format!(
            "unknown subcommand {}\n{TOP_USAGE}",
            subcommand.display()
        ));
    };

    let mut input = None;
    let mut output = None;
    let mut memory = Vec::new();
    let mut dumps = Vec::new();
    let mut vcd = None;
    let mut delay = 0_usize;
    let mut max_cycles = None;

    while let Some(argument) = iter.next() {
        let arg = argument.as_ref();

        if arg == "-o" {
            if !is_run {
                return Err(format!("unknown option \"-o\"\n{usage}"));
            }
            let Some(path) = iter.next() else {
                return Err(usage.to_owned());
            };
            if output.replace(PathBuf::from(path.as_ref())).is_some() {
                return Err("the command takes one output file".to_owned());
            }
        } else if arg == "--mem" {
            let Some(spec) = iter.next() else {
                return Err(usage.to_owned());
            };
            memory.push(parse_memory(spec.as_ref())?);
        } else if arg == "--dump-mem" {
            let Some(spec) = iter.next() else {
                return Err(usage.to_owned());
            };
            dumps.push(parse_dump(spec.as_ref())?);
        } else if arg == "--vcd" {
            let Some(path) = iter.next() else {
                return Err(usage.to_owned());
            };
            if vcd.replace(PathBuf::from(path.as_ref())).is_some() {
                return Err("the command takes one --vcd file".to_owned());
            }
        } else if arg == "--delay" {
            let Some(val) = iter.next() else {
                return Err(usage.to_owned());
            };
            delay = parse_usize(val.as_ref(), "--delay")?;
        } else if arg == "--max-cycles" {
            let Some(val) = iter.next() else {
                return Err(usage.to_owned());
            };
            let cycles = parse_usize(val.as_ref(), "--max-cycles")?;
            if cycles == 0 {
                return Err("--max-cycles must be greater than zero".to_owned());
            }
            max_cycles = Some(cycles);
        } else if arg.to_str().is_some_and(|text| text.starts_with('-')) {
            return Err(format!("unknown option {}\n{usage}", arg.display()));
        } else if input.replace(PathBuf::from(arg)).is_some() {
            return Err("the command takes one input file".to_owned());
        }
    }

    let Some(input) = input else {
        return Err(usage.to_owned());
    };

    let sim = SimOptions {
        input,
        memory,
        dumps,
        vcd,
        delay,
        max_cycles,
    };

    if is_run {
        let Some(output) = output else {
            return Err(usage.to_owned());
        };
        Ok(Command::Run { sim, output })
    } else {
        Ok(Command::Diff { sim })
    }
}

fn parse_usize(value: &OsStr, flag: &str) -> Result<usize, String> {
    let Some(text) = value.to_str() else {
        return Err(format!("invalid {flag} value {}", value.display()));
    };
    let parsed = parse_u64(text)
        .and_then(|num| usize::try_from(num).ok())
        .ok_or_else(|| format!("invalid {flag} value {text:?}"))?;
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
