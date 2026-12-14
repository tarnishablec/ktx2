//! Invariants established by parsing, including on the permissive read path.

use crate::{Header, Index, ParseError, ParseResult, Reader};

impl Header {
    pub(crate) fn check_required_fields(&self) -> ParseResult<()> {
        if self.pixel_width == 0 {
            return Err(ParseError::ZeroWidth);
        }
        if self.face_count == 0 {
            return Err(ParseError::ZeroFaceCount);
        }
        Ok(())
    }
}

impl Index {
    pub(crate) fn check_bounds(&self, len: usize) -> ParseResult<()> {
        // Preserve the parser's offset widths and its requirement for subsequent image data.
        let dfd_end = self
            .dfd_byte_offset
            .checked_add(self.dfd_byte_length)
            .ok_or(ParseError::UnexpectedEnd)?;
        let kvd_end = self
            .kvd_byte_offset
            .checked_add(self.kvd_byte_length)
            .ok_or(ParseError::UnexpectedEnd)?;
        let sgd_end = self
            .sgd_byte_offset
            .checked_add(self.sgd_byte_length)
            .ok_or(ParseError::UnexpectedEnd)?;
        if self.dfd_byte_length < 4 || dfd_end as usize >= len || kvd_end as usize >= len || sgd_end >= len as u64 {
            return Err(ParseError::UnexpectedEnd);
        }
        Ok(())
    }
}

impl<Data: AsRef<[u8]>> Reader<Data> {
    pub(crate) fn check_level_bounds(&self) -> ParseResult<()> {
        let index = self.level_index();
        if index.len() != self.header.level_count.max(1) as usize {
            return Err(ParseError::UnexpectedEnd);
        }
        for level in index {
            let end = level
                .byte_offset
                .checked_add(level.byte_length)
                .ok_or(ParseError::UnexpectedEnd)?;
            if end > self.data().len() as u64 {
                return Err(ParseError::UnexpectedEnd);
            }
        }
        Ok(())
    }
}
