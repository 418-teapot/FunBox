//! Command-line argument parsing for `fun-as` and `fun-disasm`.

use std::env;
use std::path::PathBuf;

/// Input and optional output paths (`None` under `--verify-diagnostics`).
pub struct Arguments {
    /// Input file path.
    pub input: PathBuf,
    /// Output file path (`None` under `--verify-diagnostics`).
    pub output: Option<PathBuf>,
}

/// Parses input, output, and optional `--verify-diagnostics` CLI arguments.
///
/// # Errors
///
/// Returns an error string with usage or argument diagnostics.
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
