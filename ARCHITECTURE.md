# KTX2 parsing and validation

The parser accepts structurally readable KTX2 files, including legacy data.
An importer can check the container against the mandatory rules of
[KTX 2.0.4](https://registry.khronos.org/KTX/specs/2.0/ktxspec.v2.html)
without creating a second reader. The library supports `no_std` with `alloc`.

## Execution

```text
File bytes
    |
    v
Reader::new ----------------------------------------> ParseError
    |       decode header and check section bounds
    |       parse DFD blocks and check level ranges
    v
Reader
    +-- header(), dfd_blocks(), level_index(), levels()
    +-- key_value_data()     skip malformed entries
    |
    +-- validate() ---------------------------------> ValidationError
            |                                         first failed rule
            +-- header fields and format lookup
            +-- section order and alignment
            +-- DFD layout and effective block size
            +-- level lengths, offsets and padding
            +-- metadata and animation status
            +-- BasisLZ tables and image descriptors
            |
            v
          Ok(())
```

[Structural checks](src/validation/structural.rs) run during decoding.
Each accessor relies on the same stable input buffer for the lifetime of the
reader. [Header validation](src/validation/header.rs) also supports a header
constructed by the caller. It does not require offsets into a real file.
The [reader](src/validation/mod.rs) uses the same field rules and relies on
construction for the nonzero fields and in-bounds ranges.

## Data dependencies

| Check | Inputs and ownership |
| --- | --- |
| [Sections](src/validation/index.rs) | The index fixes the order of the descriptor, metadata and optional global data. Alignment gaps must contain zeros. |
| [DFD](src/validation/dfd.rs) | The parsed blocks and the [format generator](src/dfd/generate.rs) describe the actual and expected sample layouts. The original bytes retain the total size and flag bits omitted by permissive parsing. |
| [Mip levels](src/validation/level.rs) | The base-first index is traversed against the file from end to start. Checked size calculations account for layers, faces, block depth, partially filled blocks and PVRTC1 minimum grids. |
| [Metadata](src/validation/key_value.rs) | Both paths share entry decoding. Validation reports framing errors, checks sorted unique keys and standard values, and leaves application values opaque. |
| [Supercompression](src/validation/supercompression.rs) | BasisLZ descriptors depend on the mip index, ETC1S sample count and animation metadata. Slice ranges are relative to their mip. |

The reader retains the decoded header and descriptor blocks. Explicit
validation may construct a small reference descriptor for a known Vulkan
format. It walks borrowed index entries and metadata without copying the
payload or caching a second index. The BasisLZ check walks the index again to
match image descriptors to the correct levels.

## Scope and compatibility

- Invalid structures fail with `ParseError`. A readable file can still return
  `ValidationError` for a semantic violation. Unsupported extensions, including
  unknown format layouts, extra descriptor blocks, custom multi-plane layouts
  and proprietary compression, return `ValidationError::Unsupported`.
- The validator checks standard key encoding and cross-field constraints.
  Application metadata, external API format mappings and the meaning of custom
  sample channels remain the producer's responsibility.
- Encoded image content, decompression, checksums, transcoding and GPU support
  are outside the container check. The library never invokes the Khronos CLI.
- Legacy supercompressed descriptors with all plane sizes zero use known
  format information to recover the block size. Integer and depth/stencil
  descriptors require unspecified primaries and transfer under section 3.10.1.
  The existing generator defaults and `data/test_tex.ktx2` predate that rule.
  The sample remains readable, and the strict check reports its color fields.
  The Khronos 5.0.0-rc1 validator accepts this sample.

## Verification

[Container tests](tests/validation.rs) exercise the format table, legacy
sample, malformed input and independent header checks. [CLI integration
tests](tests/validation_cli.rs) pipe raw pixels through Khronos tools to create
Zstd, Zlib, UASTC and BasisLZ files and check mutations of their descriptors.
The CLI is needed for integration tests only.
