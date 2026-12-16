//! Command-line argument parsing for `fun-emu`.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

use isa::AddressSpace;

/// One `--mem space:address=file` preload specification.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MemoryRegionArg {
    /// Target address space.
    pub space: AddressSpace,
    /// Starting byte address.
    pub address: u64,
    /// Host file containing initial bytes.
    pub file: PathBuf,
}

/// One `--dump-mem space:address:size=file` output specification.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DumpRegionArg {
    /// Target address space.
    pub space: AddressSpace,
    /// Starting byte address.
    pub address: u64,
    /// Number of bytes to dump.
    pub size: usize,
    /// Host file to write.
    pub file: PathBuf,
}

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
        return Err(format!("unknown subcommand {subcommand:?}\n{TOP_USAGE}"));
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
            return Err(format!("unknown option {arg:?}\n{usage}"));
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
        return Err(format!("invalid {flag} value {value:?}"));
    };
    let parsed = parse_u64(text)
        .and_then(|num| usize::try_from(num).ok())
        .ok_or_else(|| format!("invalid {flag} value {text:?}"))?;
    Ok(parsed)
}

fn split_spec<'a>(
    spec: &'a OsStr,
    flag: &str,
    expected: &str,
) -> Result<(&'a str, &'a str, &'a str), String> {
    let Some(text) = spec.to_str() else {
        return Err(format!("invalid {flag} specification {spec:?}"));
    };
    let Some((location, file)) = text.split_once('=') else {
        return Err(format!(
            "invalid {flag} specification {text:?}: expected {expected}"
        ));
    };

    if file.is_empty() {
        return Err(format!(
            "invalid {flag} specification {text:?}: missing file path"
        ));
    }

    Ok((text, location, file))
}

fn parse_space(
    flag: &str,
    text: &str,
    space_name: &str,
) -> Result<AddressSpace, String> {
    AddressSpace::from_name(space_name).ok_or_else(|| {
        format!("unknown address space {space_name:?} in {flag} {text:?}")
    })
}

fn parse_memory(spec: &OsStr) -> Result<MemoryRegionArg, String> {
    let (text, location, file) =
        split_spec(spec, "--mem", "space:address=file")?;
    let Some((space_name, addr_text)) = location.split_once(':') else {
        return Err(format!(
            "invalid --mem specification {text:?}: expected space:address=file"
        ));
    };
    let space = parse_space("--mem", text, space_name)?;
    let address = parse_u64(addr_text).ok_or_else(|| {
        format!("invalid address {addr_text:?} in --mem {text:?}")
    })?;

    Ok(MemoryRegionArg {
        space,
        address,
        file: PathBuf::from(file),
    })
}

fn parse_dump(spec: &OsStr) -> Result<DumpRegionArg, String> {
    let (text, location, file) =
        split_spec(spec, "--dump-mem", "space:address:size=file")?;
    let mut parts = location.split(':');
    let (Some(space_name), Some(addr_text), Some(size_text), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(format!(
            "invalid --dump-mem specification {text:?}: expected space:address:size=file"
        ));
    };
    let space = parse_space("--dump-mem", text, space_name)?;
    let address = parse_u64(addr_text).ok_or_else(|| {
        format!("invalid address {addr_text:?} in --dump-mem {text:?}")
    })?;
    let size = parse_u64(size_text)
        .and_then(|value| usize::try_from(value).ok())
        .ok_or_else(|| {
            format!("invalid size {size_text:?} in --dump-mem {text:?}")
        })?;

    Ok(DumpRegionArg {
        space,
        address,
        size,
        file: PathBuf::from(file),
    })
}

fn parse_u64(text: &str) -> Option<u64> {
    let hex = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X"));

    if let Some(digits) = hex {
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        u64::from_str_radix(digits, 16).ok()
    } else {
        if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        text.parse::<u64>().ok()
    }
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
