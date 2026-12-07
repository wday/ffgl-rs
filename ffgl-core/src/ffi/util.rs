use core::slice;

/// Copies up to `max_to_write` UTF-8 bytes from `string` (stopping at any interior NUL byte)
/// into the host-provided buffer at `address`. If room remains inside `max_to_write`, a
/// trailing NUL byte is also written.
///
/// Does nothing if `address` is null or `max_to_write == 0`.
///
/// # Safety
/// When `address` is non-null and `max_to_write > 0`, `address` must point to at least
/// `max_to_write` bytes of writable memory valid for the duration of this call.
pub unsafe fn copy_str_to_host_buffer(address: *mut u8, max_to_write: usize, string: &str) {
    if address.is_null() || max_to_write == 0 {
        return;
    }

    let bytes = string.as_bytes().split(|&b| b == 0).next().unwrap_or(&[]);
    let copy_len = bytes.len().min(max_to_write);

    // SAFETY: `address` was checked non-null and `max_to_write > 0`; caller guarantees
    // `address` points to `max_to_write` writable bytes.
    let target = unsafe { slice::from_raw_parts_mut(address, max_to_write) };
    target[..copy_len].copy_from_slice(&bytes[..copy_len]);
    if copy_len < max_to_write {
        target[copy_len] = 0;
    }
}
