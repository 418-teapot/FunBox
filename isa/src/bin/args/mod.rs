//! Command-line argument parsing for `fun-as` and `fun-disasm`.

use std::env;
use std::path::PathBuf;

/// The input file and optional output file (`None` under `--verify-diagnostics`)
/// a command was given.
pub struct Arguments {
    /// The file the command reads.
    pub input: PathBuf,
    /// The file the command writes (`None` when `--verify-diagnostics` is requested).
    pub output: Option<PathBuf>,
}

/// Reads the input file, output file, and optional `--verify-diagnostics` flag
/// (when `allow_verify` is `true`) the command was given, which its usage line
/// `usage` states.
///
/// When `--verify-diagnostics` is passed, `output` is returned as `None`.
///
/// # Errors
///
/// Returns the report the command prints on its standard error: the usage line
/// when an argument is missing, and what is wrong with an argument when it is
/// not one the command takes.
pub fn read(usage: &str, allow_verify: bool) -> Result<Arguments, String> {
    let mut input = None;
    let mut output = None;
    let mut verify_diagnostics = false;
    let mut arguments = env::args_os().skip(1);

    while let Some(argument) = arguments.next() {
        if argument == "-o" {
            let Some(path) = arguments.next() else {
                return Err(usage.to_owned());
            };

            if output.replace(PathBuf::from(path)).is_some() {
                return Err("the command takes one output file".to_owned());
            }
        } else if allow_verify && argument == "--verify-diagnostics" {
            if verify_diagnostics {
                return Err(
                    "the command takes one --verify-diagnostics option"
                        .to_owned(),
                );
            }
            verify_diagnostics = true;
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
    if !verify_diagnostics && output.is_none() {
        return Err(usage.to_owned());
    }

    if verify_diagnostics {
        output = None;
    }

    Ok(Arguments { input, output })
}
