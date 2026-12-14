use crate::dfd::generate::Builder;
use crate::{ColorModel, Format, Header, SupercompressionScheme, ValidationError};

impl Header {
    /// Check the header fields of a parsed or manually constructed header.
    ///
    /// Includes the texture shape, format, type size, mip count and compression
    /// scheme. Section offsets, data lengths and rules requiring the DFD are
    /// checked by [`Reader::validate`](crate::Reader::validate).
    pub fn validate(&self) -> Result<(), ValidationError> {
        self.check_required_fields()
            .map_err(|_| ValidationError::Header("pixelWidth and faceCount must be nonzero"))?;
        self.validate_fields().map(|_| ())
    }

    // A Reader already passed check_required_fields. Share one format lookup
    // between the header rules and the subsequent descriptor checks.
    pub(super) fn validate_fields(&self) -> Result<Option<Builder>, ValidationError> {
        use ValidationError::{Header as Invalid, Unsupported};
        match self.face_count {
            1 => {}
            6 if self.pixel_width == self.pixel_height && self.pixel_depth == 0 => {}
            6 => return Err(Invalid("cubemap faces must be square and two-dimensional")),
            _ => return Err(Invalid("faceCount must be 1 or 6")),
        }
        if self.pixel_depth != 0 && self.pixel_height == 0 {
            return Err(Invalid("a 3D texture needs a nonzero height"));
        }

        let longest = self.pixel_width.max(self.pixel_height).max(self.pixel_depth);
        if self.level_count > u32::BITS - longest.leading_zeros() {
            return Err(Invalid("levelCount exceeds the complete mip chain"));
        }

        match self.supercompression_scheme {
            None | Some(SupercompressionScheme::Zstandard | SupercompressionScheme::ZLIB) => {}
            Some(SupercompressionScheme::BasisLZ) => {
                if self.format.is_some() {
                    return Err(Invalid("BasisLZ requires VK_FORMAT_UNDEFINED"));
                }
                self.check_block_dimensions(1)?;
            }
            Some(scheme) if scheme.value() == 0x10000 => return Err(Unsupported("Asobo supercompression")),
            Some(_) => return Err(Invalid("reserved supercompressionScheme")),
        }
        let format = match self.format {
            None => {
                if self.type_size != 1 {
                    return Err(Invalid("VK_FORMAT_UNDEFINED requires typeSize 1"));
                }
                return Ok(None);
            }
            Some(format) => format,
        };

        // Table 1 prohibits scaled and multi-plane Vulkan formats.
        let builder = match Builder::from_format(format) {
            Some(builder) => builder,
            None => match format.value() {
                11..=12
                | 18..=19
                | 25..=26
                | 32..=33
                | 39..=40
                | 46..=47
                | 53..=54
                | 60..=61
                | 66..=67
                | 72..=73
                | 79..=80
                | 86..=87
                | 93..=94
                | 1000156002..=1000156006
                | 1000156012..=1000156016
                | 1000156022..=1000156026
                | 1000156029..=1000156033
                | 1000330000..=1000330003
                | 1000609012..=1000609013 => return Err(Invalid("prohibited Vulkan format")),
                _ => return Err(Unsupported("unrecognized Vulkan format")),
            },
        };
        if self.type_size != builder.type_size() {
            return Err(Invalid("typeSize disagrees with vkFormat"));
        }
        if let Builder::Compressed {
            block_dimensions,
            color_model,
            ..
        } = builder
        {
            self.check_block_dimensions(block_dimensions[2])?;
            if color_model == ColorModel::PVRTC
                && (!self.pixel_width.is_power_of_two() || !self.pixel_height.is_power_of_two())
            {
                return Err(Invalid("PVRTC1 dimensions must be powers of two"));
            }
        }
        if format.is_depth_or_stencil() && self.pixel_depth != 0 {
            return Err(Invalid("depth or stencil images cannot have a nonzero pixelDepth"));
        }
        Ok(Some(builder))
    }

    pub(super) fn check_block_dimensions(&self, block_depth: u8) -> Result<(), ValidationError> {
        if self.pixel_height == 0 || (block_depth > 1 && self.pixel_depth == 0) {
            return Err(ValidationError::Header("missing dimension for a compressed block"));
        }
        if self.level_count == 0 {
            return Err(ValidationError::Header(
                "block-compressed textures require explicit mip levels",
            ));
        }
        Ok(())
    }
}

impl Format {
    pub(super) fn is_depth_or_stencil(self) -> bool {
        matches!(
            self,
            Self::D16_UNORM
                | Self::D32_SFLOAT
                | Self::X8_D24_UNORM_PACK32
                | Self::S8_UINT
                | Self::D16_UNORM_S8_UINT
                | Self::D24_UNORM_S8_UINT
                | Self::D32_SFLOAT_S8_UINT
        )
    }
}
