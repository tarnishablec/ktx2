use crate::{Header, LevelIndex, Reader, SupercompressionScheme, ValidationError};

impl<Data: AsRef<[u8]>> Reader<Data> {
    // Return the end of the last section, before any initial mip padding.
    pub(super) fn validate_indices(&self) -> Result<u64, ValidationError> {
        use ValidationError::Index;
        let i = self.header.index;
        let mut end = Header::LENGTH as u64 + self.level_index().len() as u64 * LevelIndex::LENGTH as u64;
        if u64::from(i.dfd_byte_offset) != end {
            return Err(Index("DFD must immediately follow the level index"));
        }
        end += u64::from(i.dfd_byte_length);
        if i.kvd_byte_length == 0 {
            if i.kvd_byte_offset != 0 {
                return Err(Index("absent KVD must have offset zero"));
            }
        } else {
            if u64::from(i.kvd_byte_offset) != end || i.kvd_byte_length % 4 != 0 {
                return Err(Index("KVD must follow the DFD and occupy whole words"));
            }
            end += u64::from(i.kvd_byte_length);
        }

        if self.header.supercompression_scheme == Some(SupercompressionScheme::BasisLZ) {
            if i.sgd_byte_length == 0 || i.sgd_byte_offset != ((end + 7) & !7) {
                return Err(Index("BasisLZ requires 8-byte aligned global data after metadata"));
            }
            self.check_padding(end, i.sgd_byte_offset)?;
            // The constructor already checked this addition and the file bounds.
            end = i.sgd_byte_offset + i.sgd_byte_length;
        } else if i.sgd_byte_length != 0 || i.sgd_byte_offset != 0 {
            return Err(Index("this scheme must not have global data"));
        }
        Ok(end)
    }

    // The caller has checked both boundaries and the exact alignment gap.
    pub(super) fn check_padding(&self, start: u64, end: u64) -> Result<(), ValidationError> {
        if let Some(i) = self.data()[start as usize..end as usize].iter().position(|&b| b != 0) {
            return Err(ValidationError::Padding {
                offset: start as usize + i,
            });
        }
        Ok(())
    }
}
