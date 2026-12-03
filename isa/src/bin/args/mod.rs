//! The file arguments both commands of the ISA take: `command input -o
//! output`.

use std::env;
use std::path::PathBuf;

/// The input file and the output file a command was given.
pub struct Arguments {
    /// The file the command reads.
    pub input: PathBuf,
    /// The file the command writes.
    pub output: PathBuf,
}

/// Reads the input file and the output file the command was given, which its
/// usage line `usage` states.
///
/// # Errors
///
/// Returns the report the command prints on its standard error: the usage line
/// when an argument is missing, and what is wrong with an argument when it is
/// not one the command takes.
pub fn read(usage: &str) -> Result<Arguments, String> {
    let mut input = None;
    let mut output = None;
    let mut arguments = env::args_os().skip(1);

    while let Some(argument) = arguments.next() {
        if argument == "-o" {
            let Some(path) = arguments.next() else {
                return Err(usage.to_owned());
            };

            if output.replace(PathBuf::from(path)).is_some() {
                return Err("the command takes one output file".to_owned());
            }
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

    Ok(Arguments { input, output })
}
