// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Validated byte spans and runtime invariant-segment patch verification.

use crate::CoreError;

/// Validated byte range `[start, end)` within a source buffer.
///
/// Invariant: `start <= end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ByteSpan {
    start: usize,
    end: usize,
}

impl ByteSpan {
    /// Creates a validated span within `source_len`.
    pub fn new(start: usize, end: usize, source_len: usize) -> Result<Self, CoreError> {
        if start > end || end > source_len {
            return Err(CoreError::InvalidSpan {
                start,
                end,
                source_len,
            });
        }
        Ok(Self { start, end })
    }

    pub const fn start(self) -> usize {
        self.start
    }

    pub const fn end(self) -> usize {
        self.end
    }

    pub const fn len(self) -> usize {
        self.end - self.start
    }

    pub const fn is_empty(self) -> bool {
        self.start == self.end
    }

    /// Shifts this span by `offset` using checked arithmetic, validating against `source_len`.
    pub fn offset_by(self, offset: usize, source_len: usize) -> Result<Self, CoreError> {
        let start = self
            .start
            .checked_add(offset)
            .ok_or(CoreError::SpanOverflow)?;
        let end = self
            .end
            .checked_add(offset)
            .ok_or(CoreError::SpanOverflow)?;
        Self::new(start, end, source_len)
    }

    /// Returns the referenced byte slice if in bounds.
    pub fn slice(self, source: &[u8]) -> Result<&[u8], CoreError> {
        source
            .get(self.start..self.end)
            .ok_or(CoreError::InvalidSpan {
                start: self.start,
                end: self.end,
                source_len: source.len(),
            })
    }
}

/// One targeted byte-range replacement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchOp {
    pub span: ByteSpan,
    pub replacement: Vec<u8>,
}

/// Result of applying a [`PatchPlan`] with runtime invariant-segment verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchResult {
    pub bytes: Vec<u8>,
    pub unchanged_segment_count: usize,
    pub verified_unchanged_bytes: usize,
}

/// Ordered, non-overlapping set of targeted byte replacements.
#[derive(Debug, Default)]
pub struct PatchPlan {
    ops: Vec<PatchOp>,
}

impl PatchPlan {
    pub fn new() -> Self {
        Self { ops: Vec::new() }
    }

    pub fn push(&mut self, span: ByteSpan, replacement: Vec<u8>) {
        self.ops.push(PatchOp { span, replacement });
    }

    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    /// Applies all patches to `source` and verifies that every byte outside the patched spans
    /// matches `source` byte-for-byte.
    pub fn apply_and_verify(mut self, source: &[u8]) -> Result<PatchResult, CoreError> {
        if self.ops.is_empty() {
            return Ok(PatchResult {
                bytes: source.to_vec(),
                unchanged_segment_count: 1,
                verified_unchanged_bytes: source.len(),
            });
        }

        self.ops.sort_by_key(|op| (op.span.start(), op.span.end()));

        // Validate bounds, non-overlap, and compute exact output capacity with checked math.
        let mut prev_end: usize = 0;
        let mut out_len: usize = 0;
        for op in &self.ops {
            let start = op.span.start();
            let end = op.span.end();
            if end > source.len() {
                return Err(CoreError::InvalidSpan {
                    start,
                    end,
                    source_len: source.len(),
                });
            }
            if start < prev_end {
                return Err(CoreError::OverlappingPatch {
                    prev_end,
                    next_start: start,
                });
            }
            let unchanged_len = start.checked_sub(prev_end).ok_or(CoreError::SpanOverflow)?;
            out_len = out_len
                .checked_add(unchanged_len)
                .and_then(|n| n.checked_add(op.replacement.len()))
                .ok_or(CoreError::SpanOverflow)?;
            prev_end = end;
        }
        let tail_len = source
            .len()
            .checked_sub(prev_end)
            .ok_or(CoreError::SpanOverflow)?;
        out_len = out_len
            .checked_add(tail_len)
            .ok_or(CoreError::SpanOverflow)?;

        let mut output = Vec::with_capacity(out_len);
        let mut invariant_pairs: Vec<((usize, usize), (usize, usize))> =
            Vec::with_capacity(self.ops.len() + 1);

        let mut src_cursor: usize = 0;
        for op in &self.ops {
            let dst_start = output.len();
            output.extend_from_slice(&source[src_cursor..op.span.start()]);
            let dst_end = output.len();
            invariant_pairs.push(((src_cursor, op.span.start()), (dst_start, dst_end)));

            output.extend_from_slice(&op.replacement);
            src_cursor = op.span.end();
        }

        let dst_tail_start = output.len();
        output.extend_from_slice(&source[src_cursor..]);
        let dst_tail_end = output.len();
        invariant_pairs.push(((src_cursor, source.len()), (dst_tail_start, dst_tail_end)));

        // Runtime invariant-segment verification: every unpatched segment must match byte-for-byte.
        let mut verified_unchanged_bytes: usize = 0;
        for &((orig_start, orig_end), (new_start, new_end)) in &invariant_pairs {
            let orig_seg =
                source
                    .get(orig_start..orig_end)
                    .ok_or(CoreError::InvariantSegmentViolation {
                        orig_start,
                        orig_end,
                        new_start,
                        new_end,
                    })?;
            let new_seg =
                output
                    .get(new_start..new_end)
                    .ok_or(CoreError::InvariantSegmentViolation {
                        orig_start,
                        orig_end,
                        new_start,
                        new_end,
                    })?;
            if orig_seg != new_seg {
                return Err(CoreError::InvariantSegmentViolation {
                    orig_start,
                    orig_end,
                    new_start,
                    new_end,
                });
            }
            verified_unchanged_bytes = verified_unchanged_bytes
                .checked_add(orig_seg.len())
                .ok_or(CoreError::SpanOverflow)?;
        }

        Ok(PatchResult {
            bytes: output,
            unchanged_segment_count: invariant_pairs.len(),
            verified_unchanged_bytes,
        })
    }
}
