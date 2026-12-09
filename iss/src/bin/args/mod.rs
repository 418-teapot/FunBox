use std::env;
use std::ffi::OsStr;
use std::path::PathBuf;

use isa::AddressSpace;

pub struct MemoryRegionArg {
    pub space: AddressSpace,
    pub address: u64,
    pub file: PathBuf,
}

pub struct Arguments {
    pub input: PathBuf,
    pub output: PathBuf,
    pub memory: Vec<MemoryRegionArg>,
}

/// Reads the input file, output file, and optional `--mem` regions the command
/// was given, which its usage line `usage` states.
///
/// # Errors
///
/// Returns the report the command prints on its standard error.
pub fn read(usage: &str) -> Result<Arguments, String> {
    let mut input = None;
    let mut output = None;
    let mut memory = Vec::new();
    let mut arguments = env::args_os().skip(1);

    while let Some(argument) = arguments.next() {
        if argument == "-o" {
            let Some(path) = arguments.next() else {
                return Err(usage.to_owned());
            };

            if output.replace(PathBuf::from(path)).is_some() {
                return Err("the command takes one output file".to_owned());
            }
        } else if argument == "--mem" {
            let Some(spec) = arguments.next() else {
                return Err(usage.to_owned());
            };

            memory.push(parse_memory(&spec)?);
        } else if argument
            .to_str()
            .is_some_and(|argument| argument.starts_with('-'))
        {
            return Err(format!("unknown option {argument:?}\n{usage}"));
        } else if input.replace(PathBuf::from(argument)).is_some() {
            return Err("the command takes one input file".to_owned());
        }
    }

    let Some(input) = input else {
        return Err(usage.to_owned());
    };
    let Some(output) = output else {
        return Err(usage.to_owned());
    };

    Ok(Arguments {
        input,
        output,
        memory,
    })
}

fn parse_memory(spec: &OsStr) -> Result<MemoryRegionArg, String> {
    let Some(text) = spec.to_str() else {
        return Err(format!("invalid --mem specification {spec:?}"));
    };
    let Some((location, file)) = text.split_once('=') else {
        return Err(format!(
            "invalid --mem specification {text:?}: expected space:address=file"
        ));
    };

    if file.is_empty() {
        return Err(format!(
            "invalid --mem specification {text:?}: missing file path"
        ));
    }

    let Some((space_name, addr_text)) = location.split_once(':') else {
        return Err(format!(
            "invalid --mem specification {text:?}: expected space:address=file"
        ));
    };
    let space = AddressSpace::from_name(space_name).ok_or_else(|| {
        format!("unknown address space {space_name:?} in --mem {text:?}")
    })?;
    let address = parse_address(addr_text).ok_or_else(|| {
        format!("invalid address {addr_text:?} in --mem {text:?}")
    })?;

    Ok(MemoryRegionArg {
        space,
        address,
        file: PathBuf::from(file),
    })
}

fn parse_address(text: &str) -> Option<u64> {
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
