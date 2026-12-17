use std::env;
use std::path::PathBuf;

use iss::cli::{DumpRegionArg, MemoryRegionArg, parse_dump, parse_memory};

pub struct Arguments {
    pub input: PathBuf,
    pub output: PathBuf,
    pub memory: Vec<MemoryRegionArg>,
    pub dumps: Vec<DumpRegionArg>,
}

/// Reads the input file, output file, and optional `--mem` and `--dump-mem`
/// regions the command was given, which its usage line `usage` states.
///
/// # Errors
///
/// Returns the report the command prints on its standard error.
pub fn read(usage: &str) -> Result<Arguments, String> {
    let mut input = None;
    let mut output = None;
    let mut memory = Vec::new();
    let mut dumps = Vec::new();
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
        } else if argument == "--dump-mem" {
            let Some(spec) = arguments.next() else {
                return Err(usage.to_owned());
            };

            dumps.push(parse_dump(&spec)?);
        } else if argument
            .to_str()
            .is_some_and(|argument| argument.starts_with('-'))
        {
            return Err(format!(
                "unknown option {}\n{usage}",
                argument.display()
            ));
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
        dumps,
    })
}
