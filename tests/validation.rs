mod tests {
    use ktx2::dfd::{Basic, Block};
    use ktx2::{
        ColorModel, Format, Header, Index, LevelIndex, ParseError, Reader, SupercompressionScheme, TransferFunction,
        ValidationError as Error,
    };

    const OLD: &[u8] = include_bytes!("../data/test_tex.ktx2");

    // Small independently sized payloads make it possible to exercise both
    // valid and intentionally inconsistent images without allocating a large texture.
    struct Texture {
        header: Header,
        basic: Basic,
        kvd: Vec<u8>,
    }

    impl Texture {
        fn new(format: Format) -> Self {
            let (mut basic, type_size) = Basic::from_format(format).expect("format table entry");
            // The generator's historical defaults predate the 2.0.4 integer rule.
            let name = format!("{:?}", format);
            if name
                .split('_')
                .any(|s| matches!(s, "UINT" | "SINT" | "D16" | "D24" | "D32"))
            {
                basic.color_primaries = None;
                basic.transfer_function = None;
            }
            let header = Header {
                format: Some(format),
                type_size,
                pixel_width: 1,
                pixel_height: 1,
                pixel_depth: 0,
                layer_count: 0,
                face_count: 1,
                level_count: 1,
                supercompression_scheme: None,
                index: Index {
                    dfd_byte_offset: 0,
                    dfd_byte_length: 0,
                    kvd_byte_offset: 0,
                    kvd_byte_length: 0,
                    sgd_byte_offset: 0,
                    sgd_byte_length: 0,
                },
            };
            Self {
                header,
                basic,
                kvd: Vec::new(),
            }
        }

        fn key(&mut self, key: &str, value: &[u8]) {
            let len = (key.len() + 1 + value.len()) as u32;
            self.kvd.extend_from_slice(&len.to_le_bytes());
            self.kvd.extend_from_slice(key.as_bytes());
            self.kvd.push(0);
            self.kvd.extend_from_slice(value);
            while self.kvd.len() % 4 != 0 {
                self.kvd.push(0);
            }
        }

        fn file(mut self, sizes: &[usize]) -> Vec<u8> {
            let stride = self.basic.bytes_planes[0] as usize;
            let dfd = Block::Basic(self.basic).to_vec();
            let mut file = vec![0; Header::LENGTH + LevelIndex::LENGTH * sizes.len()];
            let i = &mut self.header.index;
            i.dfd_byte_offset = file.len() as u32;
            i.dfd_byte_length = dfd.len() as u32 + 4;
            file.extend_from_slice(&i.dfd_byte_length.to_le_bytes());
            file.extend(dfd);
            if !self.kvd.is_empty() {
                i.kvd_byte_offset = file.len() as u32;
                i.kvd_byte_length = self.kvd.len() as u32;
                file.extend(self.kvd);
            }
            for (level, &size) in sizes.iter().enumerate().rev() {
                if self.header.supercompression_scheme.is_none() {
                    while file.len() % 4 != 0 || file.len() % stride != 0 {
                        file.push(0);
                    }
                }
                let entry = LevelIndex {
                    byte_offset: file.len() as u64,
                    byte_length: size as u64,
                    uncompressed_byte_length: size as u64,
                };
                let offset = Header::LENGTH + level * LevelIndex::LENGTH;
                file[offset..offset + LevelIndex::LENGTH].copy_from_slice(&entry.as_bytes());
                file.resize(file.len() + size, 0xab);
            }
            file[..Header::LENGTH].copy_from_slice(&self.header.as_bytes());
            file
        }
    }

    fn validate(file: &[u8]) -> Result<(), Error> {
        Reader::new(file).expect("structurally readable fixture").validate()
    }

    #[test]
    fn validates_all_known_vulkan_layouts() {
        for &format in Format::ALL {
            let mut texture = Texture::new(format);
            let [x, y, z, _] = texture.basic.texel_block_dimensions.map(|d| u32::from(d.get()));
            texture.header.pixel_width = x;
            texture.header.pixel_height = y;
            if z > 1 {
                texture.header.pixel_depth = z;
            }
            let words = if texture.basic.color_model == Some(ColorModel::PVRTC) {
                4
            } else {
                1
            };
            let size = words * texture.basic.bytes_planes[0] as usize;
            let file = texture.file(&[size]);
            assert_eq!(validate(&file), Ok(()), "{:?}", format);
        }
    }

    #[test]
    fn legacy_sample_remains_readable() {
        let reader = Reader::new(OLD).expect("legacy file");
        assert_eq!(reader.levels().len(), 11);
        assert!(matches!(reader.validate(), Err(Error::Dfd(_))));
        let mut bytes = OLD.to_vec();
        let dfd = reader.header().index.dfd_byte_offset as usize;
        bytes[dfd + 13..dfd + 15].fill(0);
        assert_eq!(validate(&bytes), Ok(()));
    }

    #[test]
    fn construction_still_guards_access_but_does_not_validate_shapes() {
        let mut file = Texture::new(Format::R8_UNORM).file(&[1]);
        let mut h = Reader::new(&file).expect("texture").header();
        h.face_count = 3;
        file[..Header::LENGTH].copy_from_slice(&h.as_bytes());
        assert!(matches!(validate(&file), Err(Error::Header(_))));
        h.face_count = 0;
        assert!(h.validate().is_err());
        file[..Header::LENGTH].copy_from_slice(&h.as_bytes());
        assert!(matches!(Reader::new(&file), Err(ParseError::ZeroFaceCount)));
        h.face_count = 1;
        h.index.sgd_byte_length = u64::MAX;
        h.index.sgd_byte_offset = 1;
        file[..Header::LENGTH].copy_from_slice(&h.as_bytes());
        assert!(matches!(Reader::new(&file), Err(ParseError::UnexpectedEnd)));
    }

    #[test]
    fn independent_header_checks() {
        let h = Texture::new(Format::R8_UNORM).header;
        let bad = [
            Header { pixel_width: 0, ..h },
            Header {
                face_count: 6,
                pixel_width: 2,
                ..h
            },
            Header {
                face_count: 6,
                pixel_depth: 1,
                ..h
            },
            Header {
                pixel_height: 0,
                pixel_depth: 3,
                ..h
            },
            Header { level_count: 2, ..h },
            Header { type_size: 2, ..h },
            Header {
                format: Format::new(11),
                ..h
            },
            Header {
                format: Some(Format::BC1_RGB_UNORM_BLOCK),
                level_count: 0,
                ..h
            },
            Header {
                format: Some(Format::ASTC_3x3x3_UNORM_BLOCK),
                ..h
            },
            Header {
                format: Some(Format::D16_UNORM),
                type_size: 2,
                pixel_depth: 2,
                ..h
            },
            Header {
                format: Some(Format::PVRTC1_2BPP_UNORM_BLOCK),
                pixel_width: 7,
                ..h
            },
            Header {
                supercompression_scheme: SupercompressionScheme::new(4),
                ..h
            },
            Header {
                supercompression_scheme: Some(SupercompressionScheme::BasisLZ),
                ..h
            },
        ];
        for header in bad {
            assert!(matches!(header.validate(), Err(Error::Header(_))), "{:?}", header);
        }
        assert!(matches!(
            Header {
                format: Format::new(999999999),
                ..h
            }
            .validate(),
            Err(Error::Unsupported(_))
        ));
        assert!(matches!(
            Header {
                supercompression_scheme: SupercompressionScheme::new(0x10000),
                ..h
            }
            .validate(),
            Err(Error::Unsupported(_))
        ));
        let mut zero = Texture::new(Format::R8_UNORM);
        zero.header.level_count = 0;
        assert_eq!(validate(&zero.file(&[1])), Ok(()));
    }

    #[test]
    fn checks_layout_and_non_power_of_two_alignment() {
        let mut rgb = Texture::new(Format::R8G8B8_UNORM);
        rgb.header.pixel_width = 3;
        rgb.header.level_count = 2;
        let file = rgb.file(&[9, 3]);
        assert_eq!(validate(&file), Ok(()));
        let reader = Reader::new(&file).expect("texture");
        let mut levels = reader.level_index();
        let mut base = levels.next().expect("base");
        let smallest = levels.next().expect("smallest");
        let mut bad = file.clone();
        bad[smallest.byte_offset as usize + 3] = 1;
        assert!(matches!(validate(&bad), Err(Error::Padding { .. })));
        let mut bad = file.clone();
        base.byte_offset = smallest.byte_offset;
        bad[Header::LENGTH..Header::LENGTH + LevelIndex::LENGTH].copy_from_slice(&base.as_bytes());
        assert!(matches!(validate(&bad), Err(Error::Level { .. })));
        let mut bad = file.clone();
        bad.push(0);
        assert!(matches!(validate(&bad), Err(Error::Level { .. })));
        for field in [56, 64] {
            let mut bad = file.clone();
            bad[field] = 1;
            assert!(matches!(validate(&bad), Err(Error::Index(_))));
        }
    }

    #[test]
    fn counts_layers_faces_slices_and_partial_blocks() {
        for (w, h, d, layers, faces, size) in [
            (7, 0, 0, 2, 1, 14),
            (7, 3, 0, 0, 1, 21),
            (2, 2, 0, 2, 6, 48),
            (3, 2, 4, 2, 1, 48),
        ] {
            let mut texture = Texture::new(Format::R8_UNORM);
            texture.header = Header {
                pixel_width: w,
                pixel_height: h,
                pixel_depth: d,
                layer_count: layers,
                face_count: faces,
                ..texture.header
            };
            texture.header.level_count = 2;
            let smaller = (w / 2).max(1) * (h / 2).max(1) * (d / 2).max(1) * layers.max(1) * faces;
            assert_eq!(validate(&texture.file(&[size, smaller as usize])), Ok(()));
        }
        let mut bc = Texture::new(Format::BC7_UNORM_BLOCK);
        bc.header.pixel_width = 5;
        bc.header.pixel_height = 7;
        bc.header.level_count = 3;
        assert_eq!(validate(&bc.file(&[64, 16, 16])), Ok(()));
        let mut huge = Texture::new(Format::R32G32B32A32_SFLOAT);
        huge.header.pixel_width = u32::MAX;
        huge.header.pixel_height = u32::MAX;
        assert!(matches!(validate(&huge.file(&[16])), Err(Error::Level { .. })));
        assert!(matches!(
            validate(&Texture::new(Format::R8_UNORM).file(&[4])),
            Err(Error::Level { .. })
        ));
    }

    #[test]
    fn descriptor_fields_are_checked_against_format() {
        let file = Texture::new(Format::R8G8B8A8_SRGB).file(&[4]);
        let start = Header::LENGTH + LevelIndex::LENGTH;
        for offset in [0, 12, 14, 15, 16, 20, 28, 31] {
            let mut changed = file.clone();
            changed[start + offset] ^= 2;
            assert!(matches!(validate(&changed), Err(Error::Dfd(_))), "offset {}", offset);
        }
        let mut changed = file.clone();
        changed[start + 4] = 1;
        assert!(matches!(validate(&changed), Err(Error::Unsupported(_))));
        let mut non_linear = Texture::new(Format::R8G8B8A8_UNORM);
        non_linear.basic = Basic::from_format_with(
            Format::R8G8B8A8_UNORM,
            false,
            Some(TransferFunction::PQEOTF),
            None,
            None,
        )
        .expect("PQ")
        .0;
        assert_eq!(validate(&non_linear.file(&[4])), Ok(()));
    }

    #[test]
    fn legacy_supercompressed_planes_and_sizes() {
        let mut z = Texture::new(Format::R8G8B8A8_UNORM);
        z.header.supercompression_scheme = Some(SupercompressionScheme::Zstandard);
        z.basic.bytes_planes = [0; 8];
        let mut file = z.file(&[9]);
        assert!(matches!(validate(&file), Err(Error::Level { .. })));
        let offset = Header::LENGTH + 16;
        file[offset..offset + 8].copy_from_slice(&4u64.to_le_bytes());
        assert_eq!(validate(&file), Ok(()));
    }

    #[test]
    fn metadata_is_strict_only_on_request() {
        let mut app = Texture::new(Format::R8_UNORM);
        app.key("app", &[255, 0, 255]);
        app.key("é", &[]);
        let mut file = app.file(&[1]);
        assert_eq!(validate(&file), Ok(()));
        let offset = Reader::new(&file).expect("fixture").header().index.kvd_byte_offset as usize;
        file[offset + 4] = 0xff;
        assert_eq!(
            Reader::new(&file).expect("fixture").key_value_data().next(),
            Some(("é", &[][..]))
        );
        assert!(matches!(validate(&file), Err(Error::KeyValue{offset:at,..}) if at==offset));
        file[offset + 4] = b'a';
        file[offset + 11] = 1;
        assert!(matches!(validate(&file), Err(Error::Padding { .. })));
        file[offset..offset + 4].fill(0xff);
        assert!(matches!(validate(&file), Err(Error::KeyValue { .. })));
        for (a, b) in [("dup", "dup"), ("b", "a"), ("", "b"), ("\u{feff}a", "b")] {
            let mut t = Texture::new(Format::R8_UNORM);
            t.key(a, b"");
            t.key(b, b"");
            assert!(matches!(validate(&t.file(&[1])), Err(Error::KeyValue { .. })));
        }
    }

    #[test]
    fn animation_and_incomplete_cubemaps() {
        let mut animated = Texture::new(Format::R8_UNORM);
        animated.header.layer_count = 2;
        let timing = [1, 0, 0, 0, 24, 0, 0, 0, 0, 0, 0, 0];
        animated.key("KTXanimData", &timing);
        assert_eq!(validate(&animated.file(&[2])), Ok(()));

        for (mask, layers, animation, valid) in [
            (0b11, 4, false, true),
            (0b11, 3, false, false),
            (0b11, 4, true, false),
            (0x80, 1, false, false),
        ] {
            let mut t = Texture::new(Format::R8_UNORM);
            t.header.layer_count = layers;
            if animation {
                t.key("KTXanimData", &timing);
            }
            t.key("KTXcubemapIncomplete", &[mask]);
            t.key("KTXorientation", b"rd\0");
            let result = validate(&t.file(&[layers as usize]));
            if valid {
                assert_eq!(result, Ok(()));
            } else {
                assert!(matches!(result, Err(Error::KeyValue { .. })));
            }
        }
    }

    #[test]
    fn custom_descriptor_and_ordered_sections() {
        let mut t = Texture::new(Format::R8_UNORM);
        t.header.format = None;
        t.key("KTXdxgiFormat__", &61u32.to_le_bytes());
        let mut file = t.file(&[1]);
        assert_eq!(validate(&file), Ok(()));
        let mut h = Reader::new(&file).expect("texture").header();
        h.index.kvd_byte_offset -= 4;
        file[..Header::LENGTH].copy_from_slice(&h.as_bytes());
        assert!(matches!(validate(&file), Err(Error::Index(_))));

        let mut novel = Texture::new(Format::R8_UNORM);
        novel.header.format = None;
        novel.basic.color_model = ColorModel::new(240);
        assert!(matches!(validate(&novel.file(&[1])), Err(Error::Unsupported(_))));
    }

    #[test]
    fn single_byte_mutations_and_truncation_do_not_panic() {
        let mut t = Texture::new(Format::R8G8B8A8_UNORM);
        t.key("KTXwriter", b"test\0");
        let mut file = t.file(&[4]);
        for i in 0..file.len() {
            assert!(Reader::new(&file[..i]).is_err());
            let original = file[i];
            for byte in [0, 1, 127, 255] {
                file[i] = byte;
                if let Ok(reader) = Reader::new(&file) {
                    let _ = reader.validate();
                    let _ = reader.key_value_data().count();
                    let _ = reader.levels().last();
                    let _ = reader.supercompression_global_data();
                }
            }
            file[i] = original;
        }
    }

    #[test]
    fn standard_metadata_rules() {
        let mut valid = Texture::new(Format::R8_UNORM);
        valid.key("KTXorientation", b"rd\0");
        valid.key("KTXswizzle", b"rrr1\0");
        valid.key("KTXwriter", b"test\0");
        valid.key("KTXwriterScParams", b"--test\0");
        assert_eq!(validate(&valid.file(&[1])), Ok(()));
        for (key, value) in [
            ("KTXorientation", &b"r\0"[..]),
            ("KTXswizzle", b"abcd\0"),
            ("KTXswizzle", b"rgba\0"),
            ("KTXwriter", b"abc"),
            ("KTXwriterScParams", b"abc\0"),
            ("KTXanimData", &[0; 12]),
            ("KTXcubemapIncomplete", &[0]),
            ("KTXglFormat", &[0; 12]),
            ("KTXmetalPixelFormat", &[0; 4]),
            ("KTXdxgiFormat__", &[0; 4]),
            ("KTXastcDecodeMode", b"bad\0"),
            ("ktxSecret", &[]),
        ] {
            let mut t = Texture::new(Format::R8_UNORM);
            t.key(key, value);
            assert!(
                matches!(validate(&t.file(&[1])), Err(Error::KeyValue { .. })),
                "{}",
                key
            );
        }
    }
}
