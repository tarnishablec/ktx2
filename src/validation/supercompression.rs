use crate::dfd::Basic;
use crate::{Reader, SupercompressionScheme, ValidationError};

impl<Data: AsRef<[u8]>> Reader<Data> {
    // KTX 2.0.4 Appendix C. Check descriptor and slice ranges, not the
    // contents of the entropy-coded tables or the compressed images.
    pub(super) fn validate_supercompression(&self, basic: &Basic, animated: bool) -> Result<(), ValidationError> {
        let h = self.header;
        if h.supercompression_scheme != Some(SupercompressionScheme::BasisLZ) {
            return Ok(());
        }

        let data = self.supercompression_global_data();
        let start = h.index.sgd_byte_offset as usize;
        let invalid = |reason| ValidationError::Supercompression { offset: start, reason };
        let header = data.get(..20).ok_or_else(|| invalid("truncated BasisLZ header"))?;
        let word = |bytes: &[u8]| u64::from(u32::from_le_bytes(bytes.try_into().expect("four-byte field")));
        let tables = word(&header[4..8]) + word(&header[8..12]) + word(&header[12..16]);
        if word(&header[16..20]) != 0 {
            return Err(invalid("ETC1S extendedByteLength must be zero"));
        }
        let descriptors_end = (data.len() as u64)
            .checked_sub(tables)
            .filter(|&end| end >= 20)
            .ok_or_else(|| invalid("truncated BasisLZ tables"))? as usize;
        let mut descriptors = data[20..descriptors_end].chunks_exact(20);
        if !descriptors.remainder().is_empty() {
            return Err(invalid("partial BasisLZ image descriptor"));
        }
        let alpha = basic.sample_information.len() == 2;
        for (level, entry) in self.level_index().enumerate() {
            let per_layer = u64::from(h.face_count) * u64::from((h.pixel_depth >> level).max(1));
            let count = per_layer
                .checked_mul(u64::from(h.layer_count.max(1)))
                .filter(|&n| n <= descriptors.len() as u64)
                .ok_or_else(|| invalid("missing BasisLZ image descriptors"))?;
            for image in 0..count {
                let offset = start + descriptors_end - descriptors.len() * 20;
                let invalid = |reason| ValidationError::Supercompression { offset, reason };
                let desc = descriptors.next().expect("checked image count");
                let flags = word(&desc[..4]);
                if flags & !2 != 0 || (flags != 0 && (!animated || image < per_layer)) {
                    return Err(invalid(
                        "invalid BasisLZ image flags or P-frame without a previous frame",
                    ));
                }
                let rgb_start = word(&desc[4..8]);
                let rgb_len = word(&desc[8..12]);
                let alpha_start = word(&desc[12..16]);
                let alpha_len = word(&desc[16..20]);
                if rgb_len == 0 || rgb_start + rgb_len > entry.byte_length {
                    return Err(invalid("invalid RGB slice"));
                }
                if alpha {
                    if alpha_len == 0 || alpha_start + alpha_len > entry.byte_length {
                        return Err(invalid("invalid alpha slice"));
                    }
                } else if alpha_start != 0 || alpha_len != 0 {
                    return Err(invalid("unexpected alpha slice"));
                }
            }
        }
        if descriptors.len() != 0 {
            return Err(invalid("too many BasisLZ image descriptors"));
        }
        Ok(())
    }
}
