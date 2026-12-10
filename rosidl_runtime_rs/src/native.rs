// Copyright 2026 Open Source Robotics Foundation, Inc.
// SPDX-License-Identifier: Apache-2.0

//! Bindings to the C helpers of `rosidl_buffer`, shared by runtime sequences and buffer APIs.

use std::ffi::{c_char, c_int, c_void};
use std::fmt;
use std::sync::Once;

/// Declarations from `rosidl_buffer/c_helpers.h` and the `rcutils` logging API.
mod ffi {
    use super::{c_char, c_int, c_void};

    #[link(name = "rosidl_buffer")]
    extern "C" {
        pub fn rosidl_buffer_uint8_destroy(buffer_ptr: *mut c_void);
        pub fn rosidl_buffer_uint8_create(
            data: *const u8,
            size: usize,
            buffer_ptr: *mut *mut c_void,
        ) -> c_int;
        pub fn rosidl_buffer_uint8_clone(
            buffer_ptr: *const c_void,
            clone_ptr: *mut *mut c_void,
        ) -> c_int;
        pub fn rosidl_buffer_uint8_get_size(buffer_ptr: *const c_void, size: *mut usize) -> c_int;
        pub fn rosidl_buffer_uint8_get_backend_type(
            buffer_ptr: *const c_void,
            backend_type: *mut c_char,
            capacity: usize,
            length: *mut usize,
        ) -> c_int;
        pub fn rosidl_buffer_uint8_copy_to_cpu(
            buffer_ptr: *const c_void,
            data: *mut u8,
            capacity: usize,
        ) -> c_int;
        pub fn rosidl_buffer_uint8_are_equal(
            lhs_ptr: *const c_void,
            rhs_ptr: *const c_void,
            are_equal: *mut bool,
        ) -> c_int;
    }

    #[link(name = "rcutils")]
    extern "C" {
        pub fn rcutils_logging_initialize() -> c_int;
        pub fn rcutils_logging_logger_is_enabled_for(name: *const c_char, severity: c_int) -> bool;
        pub fn rcutils_log(
            location: *const c_void,
            severity: c_int,
            name: *const c_char,
            format: *const c_char,
            ...
        );
    }
}

/// `ROSIDL_BUFFER_RET_OK`
const RET_OK: c_int = 0;
/// `ROSIDL_BUFFER_RET_INVALID_ARGUMENT`
const RET_INVALID_ARGUMENT: c_int = 3;
/// `RCUTILS_LOG_SEVERITY_WARN`
const SEVERITY_WARN: c_int = 30;

/// A buffer allocation or transfer failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BufferError {
    /// A native buffer operation returned a failure code.
    Native {
        /// Operation that failed.
        operation: &'static str,
        /// Native return code.
        code: i32,
    },
    /// Host allocation failed.
    Allocation(std::string::String),
}

impl fmt::Display for BufferError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Native { operation, code } => write!(f, "{operation} failed (code {code})"),
            Self::Allocation(message) => f.write_str(message),
        }
    }
}
impl std::error::Error for BufferError {}

fn check(operation: &'static str, code: c_int) -> Result<(), BufferError> {
    if code == RET_OK {
        Ok(())
    } else {
        Err(BufferError::Native { operation, code })
    }
}

/// Returns the number of bytes in a native buffer.
///
/// # Safety
/// `buffer` must point to a live `rosidl::Buffer<uint8_t>`.
pub(crate) unsafe fn size(buffer: *const c_void) -> Result<usize, BufferError> {
    let mut size = 0;
    // SAFETY: the caller provides a live buffer; `size` is a valid output.
    check("get_size", unsafe {
        ffi::rosidl_buffer_uint8_get_size(buffer, &mut size)
    })?;
    Ok(size)
}

/// Copies a native buffer, keeping its backend. The caller owns the result.
///
/// # Safety
/// `buffer` must point to a live `rosidl::Buffer<uint8_t>`.
pub(crate) unsafe fn clone(buffer: *const c_void) -> Result<*mut c_void, BufferError> {
    let mut clone = std::ptr::null_mut();
    // SAFETY: the caller provides a live buffer; `clone` is a valid output.
    check("clone", unsafe {
        ffi::rosidl_buffer_uint8_clone(buffer, &mut clone)
    })?;
    Ok(clone)
}

/// Destroys a native buffer the caller owns.
///
/// # Safety
/// `buffer` must be null or an owned `rosidl::Buffer<uint8_t>` that is not used again.
pub(crate) unsafe fn destroy(buffer: *mut c_void) {
    // SAFETY: the caller transfers ownership of the buffer.
    unsafe { ffi::rosidl_buffer_uint8_destroy(buffer) }
}

/// Compares the content of two native buffers.
///
/// # Safety
/// `lhs` and `rhs` must point to live `rosidl::Buffer<uint8_t>` objects.
pub(crate) unsafe fn are_equal(
    lhs: *const c_void,
    rhs: *const c_void,
) -> Result<bool, BufferError> {
    let mut are_equal = false;
    // SAFETY: the caller provides live buffers; `are_equal` is a valid output.
    check("are_equal", unsafe {
        ffi::rosidl_buffer_uint8_are_equal(lhs, rhs, &mut are_equal)
    })?;
    Ok(are_equal)
}

/// Compares the content of a native buffer with host bytes.
///
/// # Safety
/// `buffer` must point to a live `rosidl::Buffer<uint8_t>`.
pub(crate) unsafe fn equals_data(buffer: *const c_void, data: &[u8]) -> Result<bool, BufferError> {
    // SAFETY: the caller provides a live buffer.
    if unsafe { size(buffer) }? != data.len() {
        return Ok(false);
    }
    let mut host = vec![0; data.len()];
    // SAFETY: the caller provides a live buffer.
    unsafe { copy_to_cpu(buffer, &mut host) }?;
    Ok(host == data)
}

/// Returns the backend of a native buffer, such as `cpu` or `cuda`.
///
/// # Safety
/// `buffer` must point to a live `rosidl::Buffer<uint8_t>`.
pub(crate) unsafe fn backend_type(
    buffer: *const c_void,
) -> Result<std::string::String, BufferError> {
    let mut name = vec![0u8; 64];
    let mut length = 0;
    // SAFETY: the caller provides a live buffer; `name` has `name.len()` writable bytes.
    let mut code = unsafe {
        ffi::rosidl_buffer_uint8_get_backend_type(
            buffer,
            name.as_mut_ptr().cast(),
            name.len(),
            &mut length,
        )
    };
    if code == RET_INVALID_ARGUMENT && length >= name.len() {
        name.resize(length + 1, 0);
        // SAFETY: as above, with an array that fits the reported length.
        code = unsafe {
            ffi::rosidl_buffer_uint8_get_backend_type(
                buffer,
                name.as_mut_ptr().cast(),
                name.len(),
                &mut length,
            )
        };
    }
    check("backend_type", code)?;
    name.truncate(length);
    Ok(std::string::String::from_utf8_lossy(&name).into_owned())
}

/// Copies the content of a native buffer to host memory.
///
/// # Safety
/// `buffer` must point to a live `rosidl::Buffer<uint8_t>`.
pub(crate) unsafe fn copy_to_cpu(
    buffer: *const c_void,
    output: &mut [u8],
) -> Result<(), BufferError> {
    // SAFETY: the caller provides a live buffer; `output` carries its bounds.
    check("copy_to_cpu", unsafe {
        ffi::rosidl_buffer_uint8_copy_to_cpu(buffer, output.as_mut_ptr(), output.len())
    })
}

/// Creates a CPU-backed native buffer that holds a copy of `data`.
pub fn create_cpu(data: &[u8]) -> Result<crate::Buffer<u8>, BufferError> {
    let mut buffer = std::ptr::null_mut();
    // SAFETY: `data` carries its bounds; `buffer` is a valid output.
    check("create", unsafe {
        ffi::rosidl_buffer_uint8_create(data.as_ptr(), data.len(), &mut buffer)
    })?;
    // SAFETY: the helper returned a new buffer that this function owns.
    unsafe { into_buffer(buffer) }
}

/// Transfers a native buffer into a message buffer without copying.
///
/// # Safety
/// `buffer` must be null or point to a live `rosidl::Buffer<uint8_t>`. On success the
/// returned value owns that object, so no other owner may delete it. On failure the
/// caller keeps ownership.
pub unsafe fn into_buffer(buffer: *mut c_void) -> Result<crate::Buffer<u8>, BufferError> {
    if buffer.is_null() {
        return Err(BufferError::Native {
            operation: "adopt buffer",
            code: RET_INVALID_ARGUMENT,
        });
    }
    // SAFETY: the caller provides a live buffer.
    let size = unsafe { size(buffer) }?;
    // SAFETY: the caller transfers the sole ownership of this non-null native buffer.
    // Sequence finalization uses the canonical native buffer destructor.
    let sequence = unsafe { crate::Sequence::from_owned_rosidl_buffer(buffer, size) }
        .expect("validated native buffer");
    Ok(sequence.into())
}

/// Logs once that misplaced opaque storage is copied to CPU memory before a publish.
pub fn warn_misplaced_opaque_storage() {
    static WARNED: Once = Once::new();
    WARNED.call_once(|| {
        const NAME: &std::ffi::CStr = c"rosidl_runtime_rs";
        const MESSAGE: &std::ffi::CStr = c"A message holds a backend buffer in a field that \
            cannot carry one; only uint8[] and char[] fields can. The data is copied to CPU \
            memory before it is published.";
        // SAFETY: the strings are null-terminated and the format consumes one string.
        unsafe {
            if ffi::rcutils_logging_initialize() == 0
                && ffi::rcutils_logging_logger_is_enabled_for(NAME.as_ptr(), SEVERITY_WARN)
            {
                ffi::rcutils_log(
                    std::ptr::null(),
                    SEVERITY_WARN,
                    NAME.as_ptr(),
                    c"%s".as_ptr(),
                    MESSAGE.as_ptr(),
                );
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_buffer_transfers_to_sequence_and_remains_cloneable() {
        let mut pointer = std::ptr::null_mut();
        // SAFETY: the slice carries its bounds and `pointer` is a valid output.
        let code = unsafe { ffi::rosidl_buffer_uint8_create([1, 2, 3].as_ptr(), 3, &mut pointer) };
        assert_eq!(code, RET_OK);
        // SAFETY: `pointer` is a new buffer owned by this test.
        let buffer = unsafe { into_buffer(pointer) }.unwrap();
        assert_eq!(buffer.as_sequence().rosidl_buffer_ptr(), Some(pointer));
        assert_eq!(buffer.backend_type().unwrap(), "cpu");
        let clone = buffer.try_clone().unwrap();
        drop(buffer);
        assert_eq!(clone.to_vec().unwrap(), [1, 2, 3]);
        assert_eq!(clone, crate::Buffer::from(vec![1u8, 2, 3]));
    }

    #[test]
    fn native_sequence_copy_replaces_cpu_and_native_storage() {
        use crate::{Sequence, SequenceAlloc};

        let source = create_cpu(&[2, 4, 6]).unwrap().into_sequence();
        let mut target = Sequence::from(&[9u8][..]);
        assert!(u8::sequence_copy(&source, &mut target));
        assert!(target.is_rosidl_buffer());
        assert_ne!(target.rosidl_buffer_ptr(), source.rosidl_buffer_ptr());
        assert_eq!(target, source);
        assert!(u8::sequence_copy(&source, &mut target));
        drop(source);
        assert_eq!(target.try_to_vec().unwrap(), [2, 4, 6]);

        let cpu = Sequence::from(&[7u8, 8][..]);
        assert!(u8::sequence_copy(&cpu, &mut target));
        assert!(!target.is_rosidl_buffer());
        assert_eq!(target, cpu);
    }

    #[test]
    fn native_sequence_equality_compares_contents_in_both_directions() {
        for values in [vec![], vec![1, 2, 3]] {
            let native = create_cpu(&values).unwrap();
            let another = create_cpu(&values).unwrap();
            let cpu = crate::Buffer::from(values);
            assert_eq!(native, another);
            assert_eq!(native, cpu);
            assert_eq!(cpu, native);
            assert_ne!(native, crate::Buffer::from(vec![9u8, 8, 7]));
            assert_ne!(crate::Buffer::from(vec![9u8, 8, 7]), native);
            let different = create_cpu(&[9, 8, 7]).unwrap();
            assert_ne!(native, different);
        }
    }
}
