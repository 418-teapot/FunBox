//! `fun-isa-scala`: emits `funbox.isa` Scala definitions from crate `isa`.

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: fun-isa-scala [-o output.scala]";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(report) => {
            let _ = writeln!(io::stderr(), "fun-isa-scala: {report}");

            ExitCode::FAILURE
        }
    }
}

fn parse_output() -> Result<Option<PathBuf>, String> {
    let mut args = env::args_os().skip(1);

    match args.next() {
        None => Ok(None),
        Some(flag) if flag == "-o" => {
            let path = args.next().ok_or_else(|| USAGE.to_owned())?;
            if args.next().is_some() {
                return Err(USAGE.to_owned());
            }
            Ok(Some(PathBuf::from(path)))
        }
        Some(_) => Err(USAGE.to_owned()),
    }
}

fn run() -> Result<(), String> {
    let output = parse_output()?;
    let scala = isa::scala::render()?;

    if let Some(path) = output {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|error| {
                format!("cannot create {}: {error}", parent.display())
            })?;
        }
        fs::write(&path, scala).map_err(|error| {
            format!("cannot write {}: {error}", path.display())
        })
    } else {
        io::stdout()
            .write_all(scala.as_bytes())
            .map_err(|error| format!("cannot write stdout: {error}"))
    }
}
