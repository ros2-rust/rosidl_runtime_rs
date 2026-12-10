#![warn(missing_docs)]
//! Bindings to `rosidl_runtime_c` and related functionality for messages.

#[macro_use]
mod sequence;
#[cfg(rosidl_buffer_support)]
pub use native::BufferError;
pub use sequence::{BoundedSequence, BufferFlags, Sequence, SequenceExceedsBoundsError};

mod string;
pub use string::{BoundedString, BoundedWString, String, StringExceedsBoundsError, WString};

mod traits;
pub use traits::*;

/// Whether this runtime can convert native backend storage to CPU messages.
#[doc(hidden)]
pub const BUFFER_SUPPORT_ENABLED: bool = cfg!(rosidl_buffer_support);

#[cfg(rosidl_buffer_support)]
#[doc(hidden)]
pub mod native;

#[cfg(rosidl_buffer_support)]
mod buffer;
#[cfg(rosidl_buffer_support)]
pub use buffer::{BoundedVec, Buffer, PrimitiveSequenceAlloc};

/// CPU-only conversions cannot produce backend transfer errors.
#[cfg(not(rosidl_buffer_support))]
pub type BufferError = std::convert::Infallible;

// Generated sources may be included by ros-env without their Cargo manifests.
// Select buffer-only items from this runtime's buffer support, which the including
// crate cannot see as a cfg of its own.
#[cfg(rosidl_buffer_support)]
#[doc(hidden)]
#[macro_export]
macro_rules! cfg_buffer {
    ($($item:item)*) => { $($item)* };
}

#[cfg(not(rosidl_buffer_support))]
#[doc(hidden)]
#[macro_export]
macro_rules! cfg_buffer {
    ($($item:item)*) => {};
}
