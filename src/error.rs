use core::fmt;
#[cfg(feature = "std")]
use std::error::Error;

#[cfg(feature = "std")]
impl Error for crate::ValidationError {}

impl fmt::Display for crate::ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Header(reason) => write!(f, "invalid KTX2 header ({})", reason),
            Self::Index(reason) => write!(f, "invalid KTX2 index ({})", reason),
            Self::Dfd(reason) => write!(f, "invalid KTX2 descriptor ({})", reason),
            Self::Level { level, reason } => write!(f, "invalid mip level {} ({})", level, reason),
            Self::KeyValue { offset, reason } => write!(f, "invalid metadata at byte {} ({})", offset, reason),
            Self::Supercompression { offset, reason } => {
                write!(f, "invalid global data at byte {} ({})", offset, reason)
            }
            Self::Padding { offset } => write!(f, "nonzero padding at byte {}", offset),
            Self::Unsupported(reason) => write!(f, "cannot validate {}", reason),
        }
    }
}

/// A structural error encountered while parsing a KTX2 buffer.
#[derive(Debug)]
#[non_exhaustive]
pub enum ParseError {
    /// Unexpected magic numbers
    BadMagic,
    /// Zero pixel width
    ZeroWidth,
    /// Zero face count
    ZeroFaceCount,
    /// Data Format Descriptor had an invalid sample bit length.
    InvalidSampleBitLength,
    /// Data Format Descriptor had an invalid texel block dimension.
    InvalidTexelBlockDimension,
    /// Unexpected end of buffer
    UnexpectedEnd,
}

#[cfg(feature = "std")]
impl Error for ParseError {}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &self {
            ParseError::BadMagic => f.pad("unexpected magic numbers"),
            ParseError::ZeroWidth => f.pad("zero pixel width"),
            ParseError::ZeroFaceCount => f.pad("zero face count"),
            ParseError::InvalidSampleBitLength => f.pad("invalid sample bit length"),
            ParseError::InvalidTexelBlockDimension => f.pad("invalid texel block dimension"),
            ParseError::UnexpectedEnd => f.pad("unexpected end of buffer"),
        }
    }
}
