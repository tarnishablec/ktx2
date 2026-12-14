//! Optional KTX 2.0.4 validation. Only structural checks run during construction.

mod dfd;
mod header;
mod index;
mod key_value;
mod level;
mod structural;
mod supercompression;

use crate::{Reader, ValidationError};

impl<Data: AsRef<[u8]>> Reader<Data> {
    /// Check the container against the [KTX 2.0.4 file format](https://registry.khronos.org/KTX/specs/2.0/ktxspec.v2.html).
    ///
    /// This reuses the parsed header and descriptors, walks the level index and
    /// checks metadata, padding and global data. It never decodes or inflates
    /// image payloads. Success says nothing about the integrity of a compressed
    /// bitstream or support on a particular GPU.
    ///
    /// Returns the first failed requirement or [`ValidationError::Unsupported`]
    /// if an extension prevents validation. Recommendations are not errors.
    pub fn validate(&self) -> Result<(), ValidationError> {
        let format = self.header.validate_fields()?;
        let data_start = self.validate_indices()?;
        let (basic, block_bytes) = self.validate_dfd(format)?;
        self.validate_levels(data_start, basic, block_bytes)?;
        let animated = self.validate_key_values(basic)?;
        self.validate_supercompression(basic, animated)
    }
}
