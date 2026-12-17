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
    /// A memory write.
    Write,
}

impl MemoryOp {
    /// The lowercase name of the operation in trace output.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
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
    /// The raw unsigned value read or written, zero-extended to 64 bits.
    pub value: u64,
    /// The cache policy encoded on the instruction.
    pub cache: CachePolicy,
}

/// Error returned when mapping, reading, or writing [`Memory`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MemoryError {
    /// Mapping or reading a non-empty byte slice would exceed `u64::MAX`.
    AddressOverflow {
        /// The target address space.
        space: AddressSpace,
        /// The base address of the interval.
        address: u64,
        /// The byte length of the interval.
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
    /// Writing to a read-only address space is not permitted.
    ReadOnly {
        /// The target address space.
        space: AddressSpace,
        /// The effective byte address.
        address: u64,
        /// The requested access width.
        width: AccessWidth,
    },
    /// An access address is not a multiple of the access width in bytes.
    Unaligned {
        /// The target address space.
        space: AddressSpace,
        /// The effective byte address.
        address: u64,
        /// The requested access width.
        width: AccessWidth,
    },
    /// At least one byte of the requested access interval is unmapped.
    Unmapped {
        /// The target address space.
        space: AddressSpace,
        /// The effective byte address of the access.
        address: u64,
        /// The requested access width.
        width: AccessWidth,
    },
    /// At least one byte of the requested byte range is unmapped.
    UnmappedRange {
        /// The target address space.
        space: AddressSpace,
        /// The start byte address of the range.
        address: u64,
        /// The byte length of the range.
        len: usize,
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
            Self::ReadOnly {
                space,
                address,
                width,
            } => write!(
                formatter,
                "cannot write {}-byte value to read-only {} at {address:#018x}",
                width.bytes(),
                space.name()
            ),
            Self::Unaligned {
                space,
                address,
                width,
            } => write!(
                formatter,
                "unaligned {}-byte access in {} at {address:#018x}",
                width.bytes(),
                space.name()
            ),
            Self::Unmapped {
                space,
                address,
                width,
            } => write!(
                formatter,
                "unmapped {}-byte access in {} at {address:#018x}",
                width.bytes(),
                space.name()
            ),
            Self::UnmappedRange {
                space,
                address,
                len,
            } => write!(
                formatter,
                "unmapped {len}-byte range in {} at {address:#018x}",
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
        let Some(end) = check_range_end(space, address, data.len())? else {
            return Ok(());
        };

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

        if !address.is_multiple_of(align) {
            return Err(MemoryError::Unaligned {
                space,
                address,
                width,
            });
        }

        let segments = &self.spaces[space.index()];
        let mut bytes = [0_u8; 8];

        if !copy_from_segments(segments, address, &mut bytes[..size]) {
            return Err(MemoryError::Unmapped {
                space,
                address,
                width,
            });
        }

        Ok(u64::from_le_bytes(bytes))
    }

    /// Reads `len` consecutive bytes starting at `address` in `space`.
    ///
    /// A zero-length read returns an empty vector; non-empty reads require no
    /// alignment and stitch adjacent segments.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryError::AddressOverflow`] if the non-empty range extends
    /// past `u64::MAX`, or [`MemoryError::UnmappedRange`] if any byte in the
    /// range is not mapped.
    pub fn read_bytes(
        &self,
        space: AddressSpace,
        address: u64,
        len: usize,
    ) -> Result<Vec<u8>, MemoryError> {
        if check_range_end(space, address, len)?.is_none() {
            return Ok(Vec::new());
        }

        let segments = &self.spaces[space.index()];
        let mut slices = Vec::new();

        if !visit_mapped_spans(segments, address, len, |slice, _| {
            slices.push(slice);
        }) {
            return Err(MemoryError::UnmappedRange {
                space,
                address,
                len,
            });
        }

        let mut bytes = Vec::with_capacity(len);

        for slice in slices {
            bytes.extend_from_slice(slice);
        }

        Ok(bytes)
    }

    /// Writes the low `width` bytes of `value` in little-endian order to
    /// `address` in `space`.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryError::ReadOnly`] if `space` is not writable,
    /// [`MemoryError::Unaligned`] if `address` is not aligned to `width`, or
    /// [`MemoryError::Unmapped`] if any byte in the accessed interval is not
    /// mapped (leaving memory unmodified).
    pub fn write(
        &mut self,
        space: AddressSpace,
        address: u64,
        width: AccessWidth,
        value: u64,
    ) -> Result<(), MemoryError> {
        if !space.is_writable() {
            return Err(MemoryError::ReadOnly {
                space,
                address,
                width,
            });
        }

        let size = width.bytes();
        let align = u64::from(width.bits() / 8);

        if !address.is_multiple_of(align) {
            return Err(MemoryError::Unaligned {
                space,
                address,
                width,
            });
        }

        let segments = &mut self.spaces[space.index()];
        let mut spans = [(0_usize, 0_usize, 0_usize); 8];
        let mut span_count = 0_usize;
        let mut remaining = size;
        let mut cursor = address;

        while remaining > 0 {
            let Some((seg_idx, seg_offset, available)) =
                find_segment_span(segments, cursor)
            else {
                return Err(MemoryError::Unmapped {
                    space,
                    address,
                    width,
                });
            };
            let take = remaining.min(available);

            spans[span_count] = (seg_idx, seg_offset, take);
            span_count += 1;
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

        let src = value.to_le_bytes();
        let mut offset = 0_usize;

        for &(seg_idx, seg_offset, take) in &spans[..span_count] {
            segments[seg_idx].data[seg_offset..seg_offset + take]
                .copy_from_slice(&src[offset..offset + take]);
            offset += take;
        }

        Ok(())
    }
}

fn check_range_end(
    space: AddressSpace,
    address: u64,
    len: usize,
) -> Result<Option<u64>, MemoryError> {
    let Some(last_offset) = len.checked_sub(1) else {
        return Ok(None);
    };
    let last_offset_u64 = u64::try_from(last_offset).map_err(|_| {
        MemoryError::AddressOverflow {
            space,
            address,
            len,
        }
    })?;
    let end = address.checked_add(last_offset_u64).ok_or(
        MemoryError::AddressOverflow {
            space,
            address,
            len,
        },
    )?;

    Ok(Some(end))
}

fn copy_from_segments(
    segments: &[Segment],
    address: u64,
    dst: &mut [u8],
) -> bool {
    visit_mapped_spans(segments, address, dst.len(), |slice, offset| {
        dst[offset..offset + slice.len()].copy_from_slice(slice);
    })
}

fn visit_mapped_spans<'a, F>(
    segments: &'a [Segment],
    address: u64,
    len: usize,
    mut on_span: F,
) -> bool
where
    F: FnMut(&'a [u8], usize),
{
    if len == 0 {
        return true;
    }

    let Some((mut seg_idx, mut seg_offset, mut available)) =
        find_segment_span(segments, address)
    else {
        return false;
    };

    let mut remaining = len;
    let mut offset = 0;
    let mut cursor = address;

    loop {
        let take = remaining.min(available);

        on_span(
            &segments[seg_idx].data[seg_offset..seg_offset + take],
            offset,
        );

        offset += take;
        remaining -= take;

        if remaining == 0 {
            return true;
        }

        let Ok(step) = u64::try_from(take) else {
            return false;
        };
        let Some(next_cursor) = cursor.checked_add(step) else {
            return false;
        };

        cursor = next_cursor;
        seg_idx += 1;

        let Some(next_seg) = segments.get(seg_idx) else {
            return false;
        };

        if next_seg.start != cursor {
            return false;
        }

        seg_offset = 0;
        available = next_seg.data.len();
    }
}

fn find_segment_span(
    segments: &[Segment],
    cursor: u64,
) -> Option<(usize, usize, usize)> {
    let pos = segments.partition_point(|seg| seg.start <= cursor);
    let seg_idx = pos.checked_sub(1)?;
    let seg = segments.get(seg_idx)?;

    if cursor > seg.end {
        return None;
    }

    let seg_offset = usize::try_from(cursor - seg.start).ok()?;
    let available = seg.data.len().checked_sub(seg_offset)?;

    Some((seg_idx, seg_offset, available))
}
