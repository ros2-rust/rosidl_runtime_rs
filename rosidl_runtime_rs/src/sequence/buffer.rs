// Copyright 2026 Open Source Robotics Foundation, Inc.
// SPDX-License-Identifier: Apache-2.0

use super::{BufferFlags, Sequence, SequenceAlloc};
use crate::native;
use crate::BufferError;

impl<T: SequenceAlloc> Sequence<T> {
    /// Allocates elements, reporting native allocation failure.
    pub fn try_new(len: usize) -> Result<Self, BufferError> {
        let mut seq = Self::default();
        if !T::sequence_init(&mut seq, len) {
            return Err(BufferError::Allocation("sequence allocation failed".into()));
        }
        Ok(seq)
    }

    /// Copies contents to host memory, including opaque backend storage.
    pub fn try_to_vec(&self) -> Result<Vec<T>, BufferError>
    where
        T: Clone,
    {
        match T::sequence_to_cpu(self)? {
            Some(cpu) => Ok(cpu.as_slice().to_vec()),
            None => Ok(self.as_slice().to_vec()),
        }
    }

    /// Materializes opaque storage; ordinary CPU storage keeps its allocation.
    pub fn try_into_cpu(self) -> Result<Self, BufferError> {
        Ok(T::sequence_to_cpu(&self)?.unwrap_or(self))
    }

    /// Borrows an opaque backend object, if present.
    #[doc(hidden)]
    pub fn opaque_ptr(&self) -> Option<*mut std::ffi::c_void> {
        self.is_rosidl_buffer().then_some(self.data.cast())
    }
}

impl Sequence<u8> {
    /// Takes ownership of an opaque native byte buffer.
    ///
    /// # Safety
    /// `buffer` must point to a live `rosidl::Buffer<uint8_t>` with `size` bytes.
    /// No other owner may delete that object after this call succeeds.
    pub unsafe fn from_owned_rosidl_buffer(
        buffer: *mut std::ffi::c_void,
        size: usize,
    ) -> Option<Self> {
        if buffer.is_null() {
            return None;
        }
        Some(Self {
            data: buffer.cast(),
            size,
            capacity: size,
            _tail: std::mem::MaybeUninit::new(BufferFlags {
                _is_rosidl_buffer: true,
                _owns_rosidl_buffer: true,
            }),
        })
    }

    /// Borrows the native buffer pointer without transferring ownership.
    pub fn rosidl_buffer_ptr(&self) -> Option<*mut std::ffi::c_void> {
        self.opaque_ptr()
    }
}

pub(super) fn copy_sequence(source: &Sequence<u8>, target: &mut Sequence<u8>) -> Option<bool> {
    if !source.is_rosidl_buffer() && !target.is_rosidl_buffer() {
        return None;
    }
    let replacement = if let Some(pointer) = source.rosidl_buffer_ptr() {
        // SAFETY: source keeps the native object alive during cloning.
        let Ok(clone) = (unsafe { native::clone(pointer) }) else {
            return Some(false);
        };
        // SAFETY: the clone is a live buffer owned by this function.
        let Ok(size) = (unsafe { native::size(clone) }) else {
            // SAFETY: nothing else refers to the clone.
            unsafe { native::destroy(clone) };
            return Some(false);
        };
        // SAFETY: the clone transfers its sole ownership.
        unsafe { Sequence::from_owned_rosidl_buffer(clone, size).unwrap() }
    } else {
        let mut replacement = Sequence::default();
        if !u8::sequence_copy(source, &mut replacement) {
            return Some(false);
        }
        replacement
    };
    *target = replacement;
    Some(true)
}

pub(super) fn sequences_equal(lhs: &Sequence<u8>, rhs: &Sequence<u8>) -> Option<bool> {
    // SAFETY: pointers borrow live native objects owned by the input sequences.
    let result = match (lhs.rosidl_buffer_ptr(), rhs.rosidl_buffer_ptr()) {
        (None, None) => return None,
        (Some(lhs), Some(rhs)) => unsafe { native::are_equal(lhs, rhs) },
        (Some(buffer), None) => unsafe { native::equals_data(buffer, rhs.as_slice()) },
        (None, Some(buffer)) => unsafe { native::equals_data(buffer, lhs.as_slice()) },
    };
    Some(result.unwrap_or(false))
}

pub(super) fn sequence_to_cpu(seq: &Sequence<u8>) -> Result<Option<Sequence<u8>>, BufferError> {
    let Some(pointer) = seq.rosidl_buffer_ptr() else {
        return Ok(None);
    };
    let mut cpu = Sequence::try_new(seq.len())?;
    // SAFETY: seq retains the live byte buffer for this synchronous transfer.
    unsafe { native::copy_to_cpu(pointer, cpu.as_mut_slice()) }?;
    Ok(Some(cpu))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opaque_sequence_preserves_ownership_and_materializes_explicitly() {
        let sequence = native::create_cpu(&[3, 5, 7]).unwrap().into_sequence();
        assert!(sequence.rosidl_buffer_ptr().is_some());
        assert_eq!(sequence.len(), 3);
        assert!(format!("{sequence:?}").contains("is_rosidl_buffer"));
        assert!(std::panic::catch_unwind(|| sequence.as_slice()).is_err());
        assert_eq!(sequence.try_to_vec().unwrap(), [3, 5, 7]);
        #[cfg(feature = "serde")]
        assert_eq!(serde_json::to_string(&sequence).unwrap(), "[3,5,7]");
        let cloned = sequence.clone();
        assert_eq!(sequence, cloned);
        drop(sequence);
        assert_eq!(cloned.try_into_cpu().unwrap().as_slice(), [3, 5, 7]);
    }
}
