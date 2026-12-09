//! Sparse, address-space-isolated byte memory for the simulated core.

use std::fmt;

use isa::{AccessWidth, AddressSpace, CachePolicy};

#[cfg(test)]
mod test;

/// The kind of memory operation recorded in a [`MemoryAccess`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MemoryOp {
    /// A memory read.
    Read,
}

impl MemoryOp {
    /// The lowercase name of the operation in trace output.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Read => "read",
        }
    }
}

/// One architectural memory access observed during execution.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MemoryAccess {
    /// The operation performed.
    pub op: MemoryOp,
    /// The address space accessed.
    pub space: AddressSpace,
    /// The effective byte address accessed.
    pub address: u64,
    /// The width of the access.
    pub width: AccessWidth,
    /// The raw unsigned value read, zero-extended to 64 bits.
    pub value: u64,
    /// The cache policy encoded on the instruction.
    pub cache: CachePolicy,
}

/// Error returned when mapping or reading [`Memory`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MemoryError {
    /// Mapping a non-empty byte slice would exceed `u64::MAX`.
    AddressOverflow {
        /// The target address space.
        space: AddressSpace,
        /// The base address of the segment.
        address: u64,
        /// The byte length of the segment.
        len: usize,
    },
    /// A mapped segment overlaps an existing segment in the same space.
    Overlap {
        /// The target address space.
        space: AddressSpace,
        /// The start address of the overlapping segment.
        address: u64,
        /// The inclusive end address of the overlapping segment.
        end: u64,
    },
    /// A read address is not a multiple of the access width in bytes.
    Unaligned {
        /// The target address space.
        space: AddressSpace,
        /// The effective byte address.
        address: u64,
        /// The requested access width.
        width: AccessWidth,
    },
    /// At least one byte of the requested read interval is unmapped.
    Unmapped {
        /// The target address space.
        space: AddressSpace,
        /// The effective byte address of the read.
        address: u64,
        /// The requested access width.
        width: AccessWidth,
    },
}

impl fmt::Display for MemoryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AddressOverflow {
                space,
                address,
                len,
            } => write!(
                formatter,
                "{} segment at {address:#018x} of {len} bytes overflows 64-bit address space",
                space.name()
            ),
            Self::Overlap {
                space,
                address,
                end,
            } => write!(
                formatter,
                "{} segment {address:#018x}..={end:#018x} overlaps an existing segment",
                space.name()
            ),
            Self::Unaligned {
                space,
                address,
                width,
            } => write!(
                formatter,
                "unaligned {}-byte read in {} at {address:#018x}",
                width.bytes(),
                space.name()
            ),
            Self::Unmapped {
                space,
                address,
                width,
            } => write!(
                formatter,
                "unmapped {}-byte read in {} at {address:#018x}",
                width.bytes(),
                space.name()
            ),
        }
    }
}

impl std::error::Error for MemoryError {}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Segment {
    start: u64,
    end: u64,
    data: Vec<u8>,
}

/// Sparse memory holding independent mapped byte intervals for each
/// [`AddressSpace`].
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Memory {
    spaces: [Vec<Segment>; AddressSpace::COUNT],
}

impl Memory {
    /// An empty memory with no mapped intervals in any address space.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            spaces: [const { Vec::new() }; AddressSpace::COUNT],
        }
    }

    /// Maps `data` at `address` inside `space`.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryError::AddressOverflow`] if the non-empty slice extends
    /// past `u64::MAX`, or [`MemoryError::Overlap`] if it overlaps an existing
    /// mapped interval in `space`.
    pub fn load(
        &mut self,
        space: AddressSpace,
        address: u64,
        data: &[u8],
    ) -> Result<(), MemoryError> {
        let Some(last_offset) = data.len().checked_sub(1) else {
            return Ok(());
        };
        let last_offset_u64 = u64::try_from(last_offset).map_err(|_| {
            MemoryError::AddressOverflow {
                space,
                address,
                len: data.len(),
            }
        })?;
        let end = address.checked_add(last_offset_u64).ok_or(
            MemoryError::AddressOverflow {
                space,
                address,
                len: data.len(),
            },
        )?;

        let segments = &mut self.spaces[space.index()];
        let Err(index) = segments.binary_search_by_key(&address, |s| s.start)
        else {
            return Err(MemoryError::Overlap {
                space,
                address,
                end,
            });
        };

        if index
            .checked_sub(1)
            .and_then(|prev| segments.get(prev))
            .is_some_and(|prev| prev.end >= address)
        {
            return Err(MemoryError::Overlap {
                space,
                address,
                end,
            });
        }

        if segments.get(index).is_some_and(|next| next.start <= end) {
            return Err(MemoryError::Overlap {
                space,
                address,
                end,
            });
        }

        segments.insert(
            index,
            Segment {
                start: address,
                end,
                data: data.to_vec(),
            },
        );

        Ok(())
    }

    /// Reads `width` bytes at `address` in `space` as a zero-extended
    /// little-endian integer.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryError::Unaligned`] if `address` is not aligned to
    /// `width`, or [`MemoryError::Unmapped`] if any byte in the accessed
    /// interval is not mapped.
    pub fn read(
        &self,
        space: AddressSpace,
        address: u64,
        width: AccessWidth,
    ) -> Result<u64, MemoryError> {
        let size = width.bytes();
        let align = u64::from(width.bits() / 8);

        if address % align != 0 {
            return Err(MemoryError::Unaligned {
                space,
                address,
                width,
            });
        }

        let segments = &self.spaces[space.index()];
        let mut bytes = [0_u8; 8];
        let mut remaining = size;
        let mut offset = 0;
        let mut cursor = address;

        while remaining > 0 {
            let pos = segments.partition_point(|seg| seg.start <= cursor);
            let Some(seg) =
                pos.checked_sub(1).and_then(|idx| segments.get(idx))
            else {
                return Err(MemoryError::Unmapped {
                    space,
                    address,
                    width,
                });
            };

            if cursor > seg.end {
                return Err(MemoryError::Unmapped {
                    space,
                    address,
                    width,
                });
            }

            let seg_offset =
                usize::try_from(cursor - seg.start).map_err(|_| {
                    MemoryError::Unmapped {
                        space,
                        address,
                        width,
                    }
                })?;
            let available = seg.data.len() - seg_offset;
            let take = remaining.min(available);

            bytes[offset..offset + take]
                .copy_from_slice(&seg.data[seg_offset..seg_offset + take]);

            offset += take;
            remaining -= take;

            if remaining > 0 {
                let step =
                    u64::try_from(take).map_err(|_| MemoryError::Unmapped {
                        space,
                        address,
                        width,
                    })?;

                cursor =
                    cursor.checked_add(step).ok_or(MemoryError::Unmapped {
                        space,
                        address,
                        width,
                    })?;
            }
        }

        Ok(u64::from_le_bytes(bytes))
    }
}
