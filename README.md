# ktx2

![GitHub Actions Workflow Status](https://img.shields.io/github/actions/workflow/status/BVE-Reborn/ktx2/build.yml?branch=trunk)
[![Crates.io](https://img.shields.io/crates/v/ktx2)](https://crates.io/crates/ktx2)
[![Documentation](https://docs.rs/ktx2/badge.svg)](https://docs.rs/ktx2)
![License](https://img.shields.io/crates/l/ktx2)

Parser for the [ktx2](https://github.khronos.org/KTX-Specification/ktxspec.v2.html) texture container format.

### Features
- [x] Async reading
- [x] Parsing
- [x] Optional container validation
- [x] [Data format description](https://github.khronos.org/KTX-Specification/ktxspec.v2.html#_data_format_descriptor)
- [x] [Key/value data](https://github.khronos.org/KTX-Specification/ktxspec.v2.html#_keyvalue_data)

### Reading and validation

`Reader::new` parses the header and descriptors and checks the ranges needed
by the accessors. Use it alone for previously checked content. At import time,
call `Reader::validate` on that same reader before consuming the mip data.

```rust
let file = std::fs::read("albedo.ktx2").expect("read texture");
let reader = ktx2::Reader::new(file).expect("parse texture");
reader.validate().expect("validate KTX2 container");

for (mip, level) in reader.levels().enumerate() {
    println!("mip {} contains {} stored bytes", mip, level.data.len());
}
```

`Header::validate` checks the shape, format, type size, mip count and compression
scheme of a standalone header. The reader includes these rules plus section
layout, DFD consistency, level sizes, alignment, metadata and BasisLZ global
data. It reports the first failure. `ValidationError::Unsupported` means a
format or extension prevents a conformance decision.

The checks target the [KTX 2.0.4 container](https://registry.khronos.org/KTX/specs/2.0/ktxspec.v2.html).
Compressed streams and texel values remain opaque. No codec or external tool
is required to use the library.

### Testing

Running tests requires the `ktx` CLI from [KTX-Software](https://github.com/KhronosGroup/KTX-Software) to be installed and available on your `PATH`.

### MSRV

The minimum supported Rust version is 1.56. MSRV bumps are treated as breaking changes.

License: Apache-2.0
