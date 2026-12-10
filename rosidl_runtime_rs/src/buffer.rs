// Copyright 2026 Open Source Robotics Foundation, Inc.
// SPDX-License-Identifier: Apache-2.0

//! Backend-neutral storage for the `buffer` representation of generated messages.
//!
//! `Buffer` wraps the runtime's `Sequence<T>` directly; there is no second native
//! storage representation. Native backends keep ownership of their allocations,
//! and device-specific access is provided by packages such as `cuda_buffer_rs`.

use std::fmt;

use crate::{BufferError, Sequence, SequenceAlloc, SequenceExceedsBoundsError};

/// Primitive element types supported by buffer storage.
pub trait PrimitiveSequenceAlloc: SequenceAlloc + Copy + PartialEq {}
macro_rules! primitive_elements {
    ($($ty:ty),*) => { $(impl PrimitiveSequenceAlloc for $ty {})* };
}
primitive_elements!(bool, u8, i8, u16, i16, u32, i32, u64, i64, f32, f64);

/// Owned sequence storage on a CPU or accelerator backend.
///
/// `as_slice` exposes contiguous CPU storage. `to_vec` copies any supported
/// backend to the host. Native accelerator storage is supported for `u8`.
///
/// ```
/// use rosidl_runtime_rs::Buffer;
///
/// let data = Buffer::from(vec![1u8, 2, 3]);
/// assert_eq!(data.as_slice(), Some(&[1, 2, 3][..]));
/// assert_eq!(data.backend_type().unwrap(), "cpu");
/// ```
#[derive(Clone, Default, PartialEq)]
pub struct Buffer<T: PrimitiveSequenceAlloc> {
    sequence: Sequence<T>,
}

impl<T: PrimitiveSequenceAlloc> Buffer<T> {
    /// Number of elements.
    pub fn len(&self) -> usize {
        self.sequence.len()
    }
    /// Whether there are no elements.
    pub fn is_empty(&self) -> bool {
        self.sequence.is_empty()
    }
    /// Returns a slice for contiguous CPU storage.
    pub fn as_slice(&self) -> Option<&[T]> {
        (!self.sequence.is_rosidl_buffer()).then(|| self.sequence.as_slice())
    }
    /// Returns exclusive access to contiguous CPU storage.
    pub fn as_mut_slice(&mut self) -> Option<&mut [T]> {
        if self.sequence.is_rosidl_buffer() {
            None
        } else {
            Some(self.sequence.as_mut_slice())
        }
    }
    /// Copies elements to host memory through the selected backend.
    pub fn to_vec(&self) -> Result<Vec<T>, BufferError> {
        self.sequence.try_to_vec()
    }
    /// Returns the storage backend, such as `cpu` or `cuda`.
    pub fn backend_type(&self) -> Result<std::string::String, BufferError> {
        let Some(pointer) = self.sequence.opaque_ptr() else {
            return Ok("cpu".into());
        };
        // SAFETY: the sequence retains this native buffer for the call.
        unsafe { crate::native::backend_type(pointer) }
    }
    /// Borrows the native transport sequence without transferring ownership.
    pub fn as_sequence(&self) -> &Sequence<T> {
        &self.sequence
    }
    /// Transfers storage into its native transport sequence without copying.
    pub fn into_sequence(self) -> Sequence<T> {
        self.sequence
    }
    /// Clones storage through the backend and reports allocation failures.
    pub fn try_clone(&self) -> Result<Self, BufferError> {
        let mut sequence = Sequence::default();
        if !T::sequence_copy(&self.sequence, &mut sequence) {
            return Err(BufferError::Native {
                operation: "clone",
                code: -1,
            });
        }
        Ok(Self { sequence })
    }
}
impl<T: PrimitiveSequenceAlloc> From<Sequence<T>> for Buffer<T> {
    fn from(sequence: Sequence<T>) -> Self {
        Self { sequence }
    }
}
impl<T: PrimitiveSequenceAlloc> From<Buffer<T>> for Sequence<T> {
    fn from(buffer: Buffer<T>) -> Self {
        buffer.into_sequence()
    }
}
impl<T: PrimitiveSequenceAlloc> From<Vec<T>> for Buffer<T> {
    fn from(values: Vec<T>) -> Self {
        Self {
            sequence: values.into(),
        }
    }
}
impl<T: PrimitiveSequenceAlloc> From<&[T]> for Buffer<T> {
    fn from(values: &[T]) -> Self {
        Self {
            sequence: values.into(),
        }
    }
}
impl<T: PrimitiveSequenceAlloc> fmt::Debug for Buffer<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Buffer")
            .field("len", &self.len())
            .field("backend", &self.backend_type())
            .finish()
    }
}
impl<T: PrimitiveSequenceAlloc + PartialOrd> PartialOrd for Buffer<T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        self.to_vec().ok()?.partial_cmp(&other.to_vec().ok()?)
    }
}

/// A Rust vector with an IDL sequence bound.
#[derive(Clone, Debug, PartialEq, PartialOrd)]
pub struct BoundedVec<T, const N: usize>(Vec<T>);
impl<T, const N: usize> Default for BoundedVec<T, N> {
    fn default() -> Self {
        Self(Vec::new())
    }
}
impl<T, const N: usize> TryFrom<Vec<T>> for BoundedVec<T, N> {
    type Error = SequenceExceedsBoundsError;
    fn try_from(values: Vec<T>) -> Result<Self, Self::Error> {
        if values.len() > N {
            return Err(SequenceExceedsBoundsError {
                len: values.len(),
                upper_bound: N,
            });
        }
        Ok(Self(values))
    }
}
impl<T, const N: usize> std::ops::Deref for BoundedVec<T, N> {
    type Target = [T];
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl<T, const N: usize> std::ops::DerefMut for BoundedVec<T, N> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
impl<T, const N: usize> IntoIterator for BoundedVec<T, N> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

#[cfg(feature = "serde")]
mod serde_impl {
    use super::*;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    impl<T: PrimitiveSequenceAlloc + Serialize> Serialize for Buffer<T> {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            self.to_vec()
                .map_err(serde::ser::Error::custom)?
                .serialize(serializer)
        }
    }
    impl<'de, T: PrimitiveSequenceAlloc + Deserialize<'de>> Deserialize<'de> for Buffer<T> {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            Ok(Vec::<T>::deserialize(deserializer)?.into())
        }
    }
    impl<T: Serialize, const N: usize> Serialize for BoundedVec<T, N> {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            self.0.serialize(serializer)
        }
    }
    impl<'de, T: Deserialize<'de>, const N: usize> Deserialize<'de> for BoundedVec<T, N> {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            Vec::<T>::deserialize(deserializer)?
                .try_into()
                .map_err(serde::de::Error::custom)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_buffer_transfers_ownership_and_preserves_values() {
        let mut buffer = Buffer::from(vec![2u32, 4, 6]);
        assert_eq!(buffer.backend_type().unwrap(), "cpu");
        buffer.as_mut_slice().unwrap()[1] = 9;
        assert_eq!(buffer.to_vec().unwrap(), vec![2, 9, 6]);
        let pointer = buffer.as_slice().unwrap().as_ptr();
        let cloned = buffer.try_clone().unwrap();
        let sequence = buffer.into_sequence();
        assert_eq!(sequence.as_slice().as_ptr(), pointer);
        drop(sequence);
        assert_eq!(cloned.as_slice().unwrap(), &[2, 9, 6]);
        fn send_sync<T: Send + Sync>() {}
        send_sync::<Buffer<u8>>();
    }

    #[test]
    fn bounded_containers_enforce_idl_limits() {
        let mut nested = BoundedVec::<_, 2>::try_from(vec![Buffer::from(vec![1u8])]).unwrap();
        nested[0] = Buffer::from(vec![2]);
        assert_eq!(
            nested.into_iter().next().unwrap().to_vec().unwrap(),
            vec![2]
        );
        assert!(BoundedVec::<u8, 2>::try_from(vec![1, 2, 3]).is_err());
    }

    #[cfg(feature = "serde")]
    #[test]
    fn serde_preserves_host_values_and_checks_bounds() {
        let buffer = Buffer::from(vec![1u8, 2]);
        assert_eq!(serde_json::to_string(&buffer).unwrap(), "[1,2]");
        let restored: Buffer<u8> = serde_json::from_str("[1,2]").unwrap();
        assert_eq!(restored, buffer);
        assert!(serde_json::from_str::<BoundedVec<Buffer<u8>, 1>>("[[1],[2]]").is_err());
        let nested: BoundedVec<Buffer<u8>, 1> = serde_json::from_str("[[1,2]]").unwrap();
        assert_eq!(serde_json::to_string(&nested).unwrap(), "[[1,2]]");
    }
}
