use crate::dfd::Basic;
use crate::{ColorModel, Reader, SupercompressionScheme, ValidationError};

impl<Data: AsRef<[u8]>> Reader<Data> {
    pub(super) fn validate_levels(&self, start: u64, basic: &Basic, block_bytes: u64) -> Result<(), ValidationError> {
        let h = self.header;
        let dimensions = [h.pixel_width, h.pixel_height, h.pixel_depth];
        let images = u64::from(h.face_count) * u64::from(h.layer_count.max(1));
        // lcm(block_bytes, 4), or byte alignment for supercompressed data.
        let alignment = if h.supercompression_scheme.is_some() {
            1
        } else {
            block_bytes
                * match block_bytes % 4 {
                    0 => 1,
                    2 => 2,
                    _ => 4,
                }
        };
        let align = |offset: u64| (offset + alignment - 1) / alignment * alignment;

        // The index is base-first, while the payload is smallest-first. Walk
        // backwards through the file without collecting or reversing the index.
        let mut next = self.data().len() as u64;
        for (level, entry) in self.level_index().enumerate() {
            let invalid = |reason| ValidationError::Level { level, reason };
            let end = entry.byte_offset + entry.byte_length;
            let expected_next = if level == 0 { end } else { align(end) };
            if entry.byte_length == 0 || expected_next != next || entry.byte_offset % alignment != 0 {
                return Err(invalid("invalid offset, order, length or alignment"));
            }
            self.check_padding(end, next)?;
            next = entry.byte_offset;

            if h.supercompression_scheme == Some(SupercompressionScheme::BasisLZ) {
                if entry.uncompressed_byte_length != 0 {
                    return Err(invalid("BasisLZ requires uncompressedByteLength zero"));
                }
                continue;
            }
            let mut size = images
                .checked_mul(block_bytes)
                .ok_or_else(|| invalid("image size overflow"))?;
            for (axis, &dimension) in dimensions.iter().enumerate() {
                let texels = u64::from((dimension >> level).max(1));
                let extent = u64::from(basic.texel_block_dimensions[axis].get());
                let mut blocks = (texels + extent - 1) / extent;
                // KDF 1.4 chapter 24 requires a minimum 2 by 2 word grid for PVRTC1.
                if axis < 2 && basic.color_model == Some(ColorModel::PVRTC) {
                    blocks = blocks.max(2);
                }
                size = size.checked_mul(blocks).ok_or_else(|| invalid("image size overflow"))?;
            }
            if entry.uncompressed_byte_length != size {
                return Err(invalid(
                    "uncompressedByteLength disagrees with the image dimensions and format",
                ));
            }
            if h.supercompression_scheme.is_none() && entry.byte_length != size {
                return Err(invalid("byteLength differs from the uncompressed size"));
            }
        }
        if next != align(start) {
            return Err(ValidationError::Index(
                "smallest mip must immediately follow aligned section data",
            ));
        }
        self.check_padding(start, next)
    }
}
