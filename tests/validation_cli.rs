//! Cross-check real files emitted by the same Khronos CLI used by validate_formats.

mod tests {
    use ktx2::{Reader, SupercompressionScheme, ValidationError};
    use std::io::Write;
    use std::process::{Command, Stdio};

    fn ktx(args: &[&str], bytes: &[u8]) -> Vec<u8> {
        let mut child = Command::new("ktx")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("Khronos ktx CLI required");
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(bytes)
            .expect("write ktx input");
        let output = child.wait_with_output().expect("wait for ktx");
        assert!(
            output.status.success(),
            "{:?} failed: {}",
            args,
            String::from_utf8_lossy(&output.stderr)
        );
        output.stdout
    }

    fn rgba() -> Vec<u8> {
        let pixels: Vec<u8> = (0..256).map(|v| v as u8).collect();
        ktx(
            &[
                "create",
                "--raw",
                "--width",
                "8",
                "--height",
                "8",
                "--format",
                "R8G8B8A8_UNORM",
                "-",
                "-",
            ],
            &pixels,
        )
    }

    #[test]
    fn khronos_compressed_files() {
        let source = rgba();
        Reader::new(&source).expect("read RGBA").validate().expect("valid RGBA");
        for options in [
            &["deflate", "--zstd", "3", "-", "-"][..],
            &["deflate", "--zlib", "3", "-", "-"],
            &["encode", "--codec", "uastc", "-", "-"],
            &["encode", "--codec", "uastc", "--zstd", "3", "-", "-"],
            &["encode", "--codec", "basis-lz", "-", "-"],
        ] {
            let data = ktx(options, &source);
            ktx(&["validate", "-"], &data);
            let reader = Reader::new(data).expect("read CLI output");
            if let Err(e) = reader.validate() {
                panic!("{:?}: {} {:?} {:?}", options, e, reader.header(), reader.basic_dfd());
            }
        }
    }

    #[test]
    fn compression_metadata_matches_the_declared_scheme() {
        let data = ktx(&["encode", "--codec", "basis-lz", "-", "-"], &rgba());
        let reader = Reader::new(&data).expect("read BasisLZ");
        let mut header = reader.header();
        let mut bad = data.clone();
        header.supercompression_scheme = Some(SupercompressionScheme::Zstandard);
        bad[..ktx2::Header::LENGTH].copy_from_slice(&header.as_bytes());
        assert!(matches!(
            Reader::new(&bad).expect("file").validate(),
            Err(ValidationError::Index(_))
        ));

        let mut bad = data.clone();
        bad[ktx2::Header::LENGTH + 16] = 1;
        assert!(matches!(
            Reader::new(&bad).expect("file").validate(),
            Err(ValidationError::Level { .. })
        ));

        let mut bad = data.clone();
        let dfd = header.index.dfd_byte_offset as usize;
        bad[dfd + 12] = ktx2::ColorModel::UASTC.value();
        assert!(matches!(
            Reader::new(&bad).expect("file").validate(),
            Err(ValidationError::Dfd(_))
        ));
    }

    #[test]
    fn basis_global_data_and_slice_bounds() {
        let data = ktx(&["encode", "--codec", "basis-lz", "-", "-"], &rgba());
        let reader = Reader::new(&data).expect("read BasisLZ");
        let header = reader.header();
        assert_eq!(header.supercompression_scheme, Some(SupercompressionScheme::BasisLZ));
        let start = header.index.sgd_byte_offset as usize;
        reader.validate().expect("valid BasisLZ");
        // Extended bytes, flags, RGB and alpha slice offsets and lengths.
        for field in [16, 20, 24, 28, 32, 36] {
            let mut damaged = data.clone();
            damaged[start + field..start + field + 4].fill(0xff);
            let result = Reader::new(damaged).expect("structurally readable").validate();
            assert!(
                matches!(result, Err(ValidationError::Supercompression { .. })),
                "field {}: {:?}",
                field,
                result
            );
        }
    }
}
