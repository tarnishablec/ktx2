use crate::dfd::generate::{Builder, Datatype};
use crate::dfd::{Basic, Block, ChannelTypeQualifiers, DataFormatFlags};
use crate::{ColorModel, ColorPrimaries, Reader, SupercompressionScheme, TransferFunction, ValidationError};
use ValidationError::{Dfd, Unsupported};

impl<Data: AsRef<[u8]>> Reader<Data> {
    // Return the descriptor and the effective bytes per block, which may be
    // missing from legacy supercompressed files (KTX 2.0.4 section 3.10.3.1).
    pub(super) fn validate_dfd(&self, format: Option<Builder>) -> Result<(&Basic, u64), ValidationError> {
        let index = self.header.index;
        let start = index.dfd_byte_offset as usize;
        if self.data()[start..start + 4] != index.dfd_byte_length.to_le_bytes() {
            return Err(Dfd("dfdTotalSize disagrees with dfdByteLength"));
        }
        if self.dfd_blocks.iter().any(|block| block.serialized_length() % 4 != 0) {
            return Err(Dfd("descriptor block size must be a multiple of four"));
        }
        let basic = match self.dfd_blocks.as_slice() {
            [] => return Err(Dfd("missing descriptor block")),
            [Block::Basic(basic)] => basic,
            blocks if blocks.iter().filter(|b| matches!(b, Block::Basic(_))).count() > 1 => {
                return Err(Dfd("duplicate basic descriptor"));
            }
            _ => return Err(Unsupported("extended or unknown descriptor blocks")),
        };
        // Basic::parse discards unknown flag bits. Inspect only the original flag byte.
        if self.data()[start + 4 + crate::dfd::BlockHeader::LENGTH + 3] != basic.flags.bits() {
            return Err(Dfd("reserved descriptor flags"));
        }
        if basic.sample_information.is_empty() {
            return Err(Dfd("missing sample information"));
        }
        if let Some(p) = basic.color_primaries {
            if !ColorPrimaries::ALL.contains(&p) {
                return Err(Unsupported("unrecognized color primaries"));
            }
        }
        if let Some(tf) = basic.transfer_function {
            if !TransferFunction::ALL.contains(&tf) {
                return Err(Unsupported("unrecognized transfer function"));
            }
        }
        let legacy = self.header.supercompression_scheme.is_some() && basic.bytes_planes == [0; 8];
        let block_bytes = match format {
            Some(builder) => {
                let depth_or_stencil = matches!(self.header.format, Some(f) if f.is_depth_or_stencil());
                if (depth_or_stencil
                    || matches!(
                        builder,
                        Builder::Standard {
                            datatype: Datatype::Uint | Datatype::Sint,
                            ..
                        }
                    ))
                    && (basic.color_primaries.is_some() || basic.transfer_function.is_some())
                {
                    return Err(Dfd(
                        "integer, depth and stencil formats require unspecified primaries and transfer",
                    ));
                }
                if depth_or_stencil && basic.flags.contains(DataFormatFlags::ALPHA_PREMULTIPLIED) {
                    return Err(Dfd("depth and stencil formats cannot have premultiplied alpha"));
                }
                basic.validate_format(builder, legacy)?
            }
            None => {
                let model = basic.color_model.ok_or(Unsupported("unspecified custom color model"))?;
                if self.header.supercompression_scheme == Some(SupercompressionScheme::BasisLZ)
                    && model != ColorModel::ETC1S
                {
                    return Err(Dfd("BasisLZ requires ETC1S"));
                }
                if model == ColorModel::ETC1S
                    && self.header.supercompression_scheme != Some(SupercompressionScheme::BasisLZ)
                {
                    return Err(Dfd("ETC1S requires BasisLZ"));
                }
                if model.value() >= 128 && model != ColorModel::ETC1S {
                    self.header
                        .check_block_dimensions(basic.texel_block_dimensions[2].get())?;
                }
                match model {
                    ColorModel::ETC1S | ColorModel::UASTC => basic.validate_universal(model, legacy)?,
                    _ if !ColorModel::ALL.contains(&model) => return Err(Unsupported("unknown custom color model")),
                    _ if model.value() >= 128 => return Err(Unsupported("custom block compression")),
                    _ if legacy => return Err(Unsupported("unsized custom block layout")),
                    _ if basic.bytes_planes[1..] != [0; 7] => return Err(Unsupported("custom multi-plane layout")),
                    _ => {
                        let bytes = basic.bytes_planes[0];
                        if bytes == 0 || basic.texel_block_dimensions[3].get() != 1 {
                            return Err(Dfd("invalid custom block layout"));
                        }
                        if basic
                            .sample_information
                            .iter()
                            .any(|s| u32::from(s.bit_offset) + u32::from(s.bit_length.get()) > u32::from(bytes) * 8)
                        {
                            return Err(Dfd("sample extends beyond its texel block"));
                        }
                        bytes
                    }
                }
            }
        };
        Ok((basic, u64::from(block_bytes)))
    }
}

impl Basic {
    fn validate_format(&self, builder: Builder, legacy: bool) -> Result<u8, ValidationError> {
        // The generator is also the authoritative table of sample layouts.
        // Compare only fields constrained by the format, not color space defaults.
        let mut expected = builder
            .build(false, None, None, None)
            .map_err(|_| Unsupported("Vulkan descriptor layout"))?;
        if expected.transfer_function == Some(TransferFunction::SRGB)
            && self.transfer_function != expected.transfer_function
        {
            return Err(Dfd("sRGB format requires sRGB transfer"));
        }
        let valid_model = if matches!(builder, Builder::Compressed { .. }) {
            self.color_model == expected.color_model
        } else {
            matches!(self.color_model, Some(ColorModel::RGBSDA | ColorModel::YUVSDA))
        };
        if !valid_model {
            return Err(Dfd("color model disagrees with vkFormat"));
        }
        if self.texel_block_dimensions != expected.texel_block_dimensions
            || (!legacy && self.bytes_planes != expected.bytes_planes)
        {
            return Err(Dfd("block dimensions or plane sizes disagree with vkFormat"));
        }
        if self.sample_information.len() != expected.sample_information.len() {
            return Err(Dfd("sample count disagrees with vkFormat"));
        }
        for (actual, reference) in self.sample_information.iter().zip(&mut expected.sample_information) {
            if matches!(builder, Builder::Subsampled422 { .. }) {
                // The horizontal chroma siting is not specified by vkFormat.
                reference.sample_positions[0] = actual.sample_positions[0];
            }
            if reference.channel_type == 15
                && self.transfer_function.unwrap_or(TransferFunction::Linear) != TransferFunction::Linear
            {
                reference.channel_type_qualifiers |= ChannelTypeQualifiers::LINEAR;
            }
            if actual != reference {
                return Err(Dfd("sample layout disagrees with vkFormat"));
            }
        }
        Ok(expected.bytes_planes[0])
    }

    fn validate_universal(&self, model: ColorModel, legacy: bool) -> Result<u8, ValidationError> {
        if self.texel_block_dimensions.map(|d| d.get()) != [4, 4, 1, 1] {
            return Err(Dfd("universal textures require 4 by 4 blocks"));
        }
        let samples = &self.sample_information;
        let mut planes = [0; 8];
        let bits = if model == ColorModel::UASTC {
            if samples.len() != 1 || !matches!(samples[0].channel_type, 0 | 3..=6) {
                return Err(Dfd("invalid UASTC channels"));
            }
            planes[0] = 16;
            128
        } else {
            match samples.as_slice() {
                [s] if matches!(s.channel_type, 0 | 3) => {}
                [a, b] if matches!((a.channel_type, b.channel_type), (0, 15) | (3, 4)) => planes[1] = 8,
                _ => return Err(Dfd("invalid ETC1S channel combination")),
            }
            planes[0] = 8;
            64
        };
        if !legacy && self.bytes_planes != planes {
            return Err(Dfd("invalid universal texture plane sizes"));
        }
        for (i, s) in samples.iter().enumerate() {
            if s.bit_length.get() != bits
                || s.bit_offset != i as u16 * 64
                || s.sample_positions != [0; 4]
                || s.lower != 0
                || s.upper != u32::MAX
                || !(s.channel_type_qualifiers - ChannelTypeQualifiers::LINEAR).is_empty()
            {
                return Err(Dfd("invalid universal texture sample"));
            }
        }
        Ok(planes[0])
    }
}
