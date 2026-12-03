//! End-to-end tests of the `fun-as` and `fun-disasm` commands.

use std::error::Error;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The assembler of the ISA.
const FUN_AS: &str = env!("CARGO_BIN_EXE_fun-as");

/// The disassembler of the ISA.
const FUN_DISASM: &str = env!("CARGO_BIN_EXE_fun-disasm");

type TestResult = Result<(), Box<dyn Error>>;

/// A directory of its own, which one test writes its files in.
struct Scratch {
    path: PathBuf,
}

impl Scratch {
    /// Makes a directory for the test called `tag`.
    fn new(tag: &str) -> Result<Self, Box<dyn Error>> {
        let tag = format!("funbox-isa-cli-{}-{tag}", std::process::id());
        let path = std::env::temp_dir().join(tag);

        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path)?;

        Ok(Self { path })
    }

    /// The file called `name` of the directory.
    fn file(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }

    /// Writes `bytes` to the file called `name`.
    fn write(
        &self,
        name: &str,
        bytes: &[u8],
    ) -> Result<PathBuf, Box<dyn Error>> {
        let path = self.file(name);

        fs::write(&path, bytes)?;

        Ok(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn run(program: &str, arguments: &[&OsStr]) -> Result<Output, Box<dyn Error>> {
    Ok(Command::new(program).args(arguments).output()?)
}

fn convert(
    program: &str,
    input: &Path,
    output: &Path,
) -> Result<Output, Box<dyn Error>> {
    run(
        program,
        &[input.as_os_str(), OsStr::new("-o"), output.as_os_str()],
    )
}

fn stderr(output: &Output) -> Result<String, Box<dyn Error>> {
    Ok(String::from_utf8(output.stderr.clone())?)
}

/// The program both commands convert: two instructions, in canonical text.
const PROGRAM: &str = "\
add.gpr.u64 r1, r2, r3
addi.gpr.f32.rne.sat r4, r5, 0x00000010
";

/// The binary form of [`PROGRAM`], little-endian.
const PROGRAM_BYTES: [u8; 16] = [
    0x00, 0x00, 0x00, 0x0c, 0x42, 0x00, 0x80, 0x00, 0x10, 0x00, 0x00, 0x00,
    0x05, 0xc1, 0x20, 0x01,
];

#[test]
fn the_two_commands_round_trip_a_program() -> TestResult {
    let scratch = Scratch::new("program")?;
    let source = scratch.write("program.s", PROGRAM.as_bytes())?;
    let binary = scratch.file("program.bin");
    let output = convert(FUN_AS, &source, &binary)?;

    assert!(
        output.status.success(),
        "fun-as failed: {}",
        stderr(&output)?
    );
    assert_eq!(fs::read(&binary)?, PROGRAM_BYTES, "the bytes of fun-as");

    let text = scratch.file("again.s");
    let output = convert(FUN_DISASM, &binary, &text)?;

    assert!(
        output.status.success(),
        "fun-disasm failed: {}",
        stderr(&output)?
    );
    assert_eq!(
        fs::read_to_string(&text)?,
        PROGRAM,
        "the text of fun-disasm"
    );

    let again = scratch.file("again.bin");
    let output = convert(FUN_AS, &text, &again)?;

    assert!(
        output.status.success(),
        "fun-as failed: {}",
        stderr(&output)?
    );
    assert_eq!(
        fs::read(&again)?,
        PROGRAM_BYTES,
        "the bytes of the round trip"
    );

    // An empty program has no text and no bytes.
    let empty = scratch.write("empty.s", b"")?;
    let empty_binary = scratch.file("empty.bin");

    assert!(convert(FUN_AS, &empty, &empty_binary)?.status.success());
    assert_eq!(fs::read(&empty_binary)?, Vec::new());

    let empty_text = scratch.file("empty-again.s");

    assert!(
        convert(FUN_DISASM, &empty_binary, &empty_text)?
            .status
            .success()
    );
    assert_eq!(fs::read_to_string(&empty_text)?, "");

    Ok(())
}

#[test]
fn fun_as_reports_a_source_error_and_writes_nothing() -> TestResult {
    let scratch = Scratch::new("source-error")?;
    let source = scratch.write(
        "broken.s",
        b"add.gpr.u64 r1, r2, r3\nadd.gpr.u128 r1, r2, r3\n",
    )?;
    let binary = scratch.file("broken.bin");
    let output = convert(FUN_AS, &source, &binary)?;

    assert!(!output.status.success(), "fun-as accepted broken source");
    assert!(!binary.exists(), "fun-as wrote an output file");

    let stderr = stderr(&output)?;

    assert!(
        stderr.contains("2:9: the ISA has no type \"u128\""),
        "the error of fun-as: {stderr}"
    );

    Ok(())
}

#[test]
fn fun_disasm_reports_a_word_it_cannot_disassemble() -> TestResult {
    let scratch = Scratch::new("disasm-error")?;
    // The bytes after the program, and what the command reports about them.
    let cases: [(&[u8], &str); 2] = [
        (
            &u64::MAX.to_le_bytes(),
            "at byte 16: 0xffffffffffffffff is not an instruction",
        ),
        (&[0_u8; 4], "at byte 16: the input ends with 4"),
    ];

    for (index, (suffix, diagnostic)) in cases.into_iter().enumerate() {
        let mut bytes = PROGRAM_BYTES.to_vec();

        bytes.extend_from_slice(suffix);

        let binary = scratch.write(&format!("broken{index}.bin"), &bytes)?;
        let source = scratch.file(&format!("broken{index}.s"));
        let output = convert(FUN_DISASM, &binary, &source)?;

        assert!(!output.status.success(), "fun-disasm accepted {suffix:?}");
        assert!(!source.exists(), "fun-disasm wrote an output file");

        let stderr = stderr(&output)?;

        assert!(
            stderr.contains(diagnostic),
            "the error of fun-disasm: {stderr}"
        );
    }

    Ok(())
}

#[test]
fn both_commands_report_a_file_they_cannot_read() -> TestResult {
    let scratch = Scratch::new("unreadable")?;
    let output = scratch.file("output");

    // A file that is not text and a file that is not there fail the same way.
    let not_text = scratch.write("program.bin", &[0xff_u8, 0xfe])?;
    let missing = scratch.file("missing");

    for (program, input) in [
        (FUN_AS, &not_text),
        (FUN_AS, &missing),
        (FUN_DISASM, &missing),
    ] {
        let run = convert(program, input, &output)?;

        assert!(!run.status.success(), "{program} read {input:?}");
        assert!(
            stderr(&run)?.contains("cannot read"),
            "the error of {program}: {}",
            stderr(&run)?
        );
    }

    Ok(())
}

/// The name, the usage line and the binary of each command.
const COMMANDS: [(&str, &str, &str); 2] = [
    ("fun-as", "usage: fun-as input.s -o output.bin", FUN_AS),
    (
        "fun-disasm",
        "usage: fun-disasm input.bin -o output.s",
        FUN_DISASM,
    ),
];

/// Asserts that `output` failed, and that it reports exactly `expected`.
#[track_caller]
fn assert_report(output: &Output, expected: &str) -> TestResult {
    assert!(
        !output.status.success(),
        "the command exited with {:?}",
        output.status
    );
    assert_eq!(stderr(output)?, expected, "the report of the command");

    Ok(())
}

#[test]
fn both_commands_report_the_arguments_they_take() -> TestResult {
    let scratch = Scratch::new("arguments")?;
    let input = scratch.write("program", PROGRAM.as_bytes())?;
    let other = scratch.write("other", PROGRAM.as_bytes())?;
    let output = scratch.file("output");
    let again = scratch.file("again");
    let to = OsStr::new("-o");
    let option = OsStr::new("-x");

    for (name, usage, program) in COMMANDS {
        // No input file and no output file.
        let bare = format!("{name}: {usage}\n");
        // An option neither command takes, which the report repeats.
        let unknown = format!("{name}: unknown option \"-x\"\n{usage}\n");
        // The operands of the command, and what it reports about them.
        let cases: [(&[&OsStr], String); 5] = [
            (&[], bare.clone()),
            (&[option], unknown),
            (&[input.as_os_str(), to], bare),
            (
                &[
                    input.as_os_str(),
                    to,
                    output.as_os_str(),
                    to,
                    again.as_os_str(),
                ],
                format!("{name}: the command takes one output file\n"),
            ),
            (
                &[input.as_os_str(), other.as_os_str(), to, output.as_os_str()],
                format!("{name}: the command takes one input file\n"),
            ),
        ];

        for (arguments, expected) in cases {
            let run = run(program, arguments)?;

            assert_report(&run, &expected)?;
        }
    }

    assert!(
        !output.exists() && !again.exists(),
        "a command wrote a file it was not given"
    );

    Ok(())
}
