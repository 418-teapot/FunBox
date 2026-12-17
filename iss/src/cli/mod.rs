//! Shared CLI memory preload/dump specification parsing and I/O helpers.

use std::ffi::OsStr;
use std::fs;
use std::path::PathBuf;

use isa::AddressSpace;

use crate::memory::Memory;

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

fn split_spec<'a>(
    spec: &'a OsStr,
    flag: &str,
    expected: &str,
) -> Result<(&'a str, &'a str, &'a str), String> {
    let Some(text) = spec.to_str() else {
        return Err(format!("invalid {flag} specification {}", spec.display()));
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

/// Parses a decimal or `0x`/`0X`-prefixed unsigned 64-bit integer.
#[must_use]
pub fn parse_u64(text: &str) -> Option<u64> {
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

/// Parses a `--mem space:address=file` specification.
///
/// # Errors
///
/// Returns a descriptive error string if the specification is malformed.
pub fn parse_memory(spec: &OsStr) -> Result<MemoryRegionArg, String> {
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

/// Parses a `--dump-mem space:address:size=file` specification.
///
/// # Errors
///
/// Returns a descriptive error string if the specification is malformed.
pub fn parse_dump(spec: &OsStr) -> Result<DumpRegionArg, String> {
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

/// Builds a [`Memory`] preloaded with all specified `--mem` regions.
///
/// # Errors
///
/// Returns an error if any file cannot be read or any segment load fails.
pub fn load_memory(regions: &[MemoryRegionArg]) -> Result<Memory, String> {
    let mut memory = Memory::new();
    for region in regions {
        let data = fs::read(&region.file).map_err(|error| {
            format!("cannot read {}: {error}", region.file.display())
        })?;
        memory
            .load(region.space, region.address, &data)
            .map_err(|error| format!("{}: {error}", region.file.display()))?;
    }
    Ok(memory)
}

/// Reads all requested `--dump-mem` byte ranges from `memory` before writing.
///
/// # Errors
///
/// Returns an error if any requested range is unmapped or overflows.
pub fn collect_dumps(
    memory: &Memory,
    dumps: &[DumpRegionArg],
) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    let mut outputs = Vec::with_capacity(dumps.len());
    for dump in dumps {
        let data = memory
            .read_bytes(dump.space, dump.address, dump.size)
            .map_err(|error| format!("{}: {error}", dump.file.display()))?;
        outputs.push((dump.file.clone(), data));
    }
    Ok(outputs)
}

/// Writes collected dump payloads to disk.
///
/// # Errors
///
/// Returns an error if any output file cannot be written.
pub fn write_dumps(outputs: Vec<(PathBuf, Vec<u8>)>) -> Result<(), String> {
    for (file, data) in outputs {
        fs::write(&file, &data).map_err(|error| {
            format!("cannot write {}: {error}", file.display())
        })?;
    }
    Ok(())
}
