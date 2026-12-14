use crate::dfd::{Basic, ChannelTypeQualifiers};
use crate::{ColorModel, Reader, ValidationError};

impl<Data: AsRef<[u8]>> Reader<Data> {
    // Keys are strictly ordered, so related standard entries can be checked
    // in a single traversal. Only the animation flag is needed by BasisLZ.
    pub(super) fn validate_key_values(&self, basic: &Basic) -> Result<bool, ValidationError> {
        let h = self.header;
        let mut entries = self.key_value_data();
        let end = h.index.kvd_byte_offset as usize + entries.data.len();
        let mut previous = None;
        let mut animated = false;
        let mut incomplete = false;
        let mut writer = false;
        while !entries.data.is_empty() {
            let offset = end - entries.data.len();
            let invalid = |reason| ValidationError::KeyValue { offset, reason };
            let (key, value) = entries.read_entry().map_err(invalid)?;
            if key.is_empty() || key.starts_with('\u{feff}') {
                return Err(invalid("empty key or byte order mark"));
            }
            if let Some(last) = previous {
                if last >= key {
                    return Err(invalid("keys must be unique and sorted"));
                }
            }
            previous = Some(key);
            // The whole section is word-aligned, so all entry padding is present.
            let data_end = offset + 4 + key.len() + 1 + value.len();
            self.check_padding(data_end as u64, (end - entries.data.len()) as u64)?;

            match key {
                "KTXanimData" => {
                    if value.len() != 12 || h.layer_count == 0 || value[4..8] == [0; 4] {
                        return Err(invalid(
                            "KTXanimData requires an array and three words with nonzero timescale",
                        ));
                    }
                    animated = true;
                }
                "KTXcubemapIncomplete" => {
                    if value.len() != 1
                        || value[0] == 0
                        || value[0] > 0x3f
                        || h.face_count != 1
                        || h.layer_count == 0
                        || h.layer_count % value[0].count_ones() != 0
                        || h.pixel_depth != 0
                        || h.pixel_width != h.pixel_height
                        || animated
                    {
                        return Err(invalid("invalid incomplete cubemap mask, shape or animation"));
                    }
                    incomplete = true;
                }
                "KTXorientation" => {
                    let valid = if h.face_count == 6 || incomplete {
                        value == b"rd\0"
                    } else if h.pixel_depth != 0 {
                        matches!(value, [b'r' | b'l', b'd' | b'u', b'o' | b'i', 0])
                    } else if h.pixel_height != 0 {
                        matches!(value, [b'r' | b'l', b'd' | b'u', 0])
                    } else {
                        matches!(value, [b'r' | b'l', 0])
                    };
                    if !valid {
                        return Err(invalid(
                            "KTXorientation disagrees with texture dimensions or face orientation",
                        ));
                    }
                }
                "KTXglFormat" => {
                    let compressed = matches!(basic.color_model, Some(model) if model.value() >= 128);
                    if h.format.is_some()
                        || value.len() != 12
                        || (compressed && (value[..4] == [0; 4] || value[4..] != [0; 8]))
                    {
                        return Err(invalid("invalid KTXglFormat mapping"));
                    }
                }
                "KTXdxgiFormat__" | "KTXmetalPixelFormat" => {
                    if h.format.is_some() || value.len() != 4 {
                        return Err(invalid(
                            "alternate format mappings require VK_FORMAT_UNDEFINED and one word",
                        ));
                    }
                }
                "KTXswizzle" => {
                    if value.len() != 5 || value[4] != 0 || !value[..4].iter().all(|c| b"rgba01".contains(c)) {
                        return Err(invalid("invalid KTXswizzle"));
                    }
                    if !matches!(h.format, Some(f) if f.is_depth_or_stencil()) {
                        let samples = &basic.sample_information;
                        let has_channel = |id| samples.iter().any(|s| s.channel_type == id);
                        // In a compressed model a single DFD sample can carry several components.
                        let available = |&c: &u8| match basic.color_model {
                            Some(ColorModel::RGBSDA) => match c {
                                b'r' => has_channel(0),
                                b'g' => has_channel(1),
                                b'b' => has_channel(2),
                                b'a' => has_channel(15),
                                _ => true,
                            },
                            Some(ColorModel::BC1A) => c != b'a' || has_channel(1),
                            Some(ColorModel::BC4) => b"r01".contains(&c),
                            Some(ColorModel::BC5) => b"rg01".contains(&c),
                            Some(ColorModel::BC6H) => c != b'a',
                            Some(ColorModel::ETC2) => match c {
                                b'g' => has_channel(1) || has_channel(2),
                                b'b' => has_channel(2),
                                b'a' => has_channel(15),
                                _ => true,
                            },
                            _ => true,
                        };
                        if !value[..4].iter().all(available) {
                            return Err(invalid("KTXswizzle references an absent channel"));
                        }
                    }
                }
                "KTXwriter" | "KTXwriterScParams" => {
                    let text = value
                        .strip_suffix(&[0])
                        .ok_or_else(|| invalid("missing writer string terminator"))?;
                    if text.contains(&0) || core::str::from_utf8(text).is_err() {
                        return Err(invalid("invalid writer string"));
                    }
                    if key == "KTXwriterScParams" && !writer {
                        return Err(invalid("KTXwriterScParams requires KTXwriter"));
                    }
                    writer = true;
                }
                "KTXastcDecodeMode" => {
                    if value != b"rgb9e5\0" && value != b"unorm8\0" {
                        return Err(invalid("invalid KTXastcDecodeMode"));
                    }
                    if value == b"unorm8\0"
                        && basic.color_model == Some(ColorModel::ASTC)
                        && basic.sample_information[0]
                            .channel_type_qualifiers
                            .contains(ChannelTypeQualifiers::FLOAT)
                    {
                        return Err(invalid("unorm8 decode mode requires LDR ASTC"));
                    }
                }
                _ if key.starts_with("KTX") || key.starts_with("ktx") => {
                    return Err(invalid("unrecognized reserved key"))
                }
                _ => {} // Application-defined values are opaque bytes.
            }
        }
        Ok(animated)
    }
}
