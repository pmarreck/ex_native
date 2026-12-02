#![no_std]
#![deny(unsafe_code)]

const MAX_INPUT: usize = 65_536;
const FAILURE: u64 = u64::MAX;

fn byte_rank_sum(bytes: &[u8]) -> u64 {
    let mut counts = [0_u64; 256];
    for &byte in bytes {
        counts[usize::from(byte)] += 1;
    }
    let mut previous = 0;
    let mut total = 0;
    for (byte, count) in (0_u64..).zip(counts) {
        // Each group occupies consecutive ranks in the sorted byte sequence.
        let ranks = count * (2 * previous + count + 1) / 2;
        total += byte * ranks;
        previous += count;
    }
    total
}

#[allow(unsafe_code)]
mod abi {
    use super::{FAILURE, MAX_INPUT, byte_rank_sum};

    /// Sum sorted byte values weighted by their one-based ranks. The return
    /// value `UINT64_MAX` reports invalid input.
    ///
    /// # Safety
    /// A non-null pointer for 1 through 65,536 bytes must point to that many
    /// initialized bytes in one allocation, readable and unchanged for this call.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn exnative_example_byte_rank_sum(bytes: *const u8, len: usize) -> u64 {
        if len == 0 {
            return 0;
        }
        if bytes.is_null() || len > MAX_INPUT {
            return FAILURE;
        }
        // SAFETY: The caller supplies the initialized buffer for this call. The
        // checks above rule out null and bound the length below isize::MAX.
        let bytes = unsafe { core::slice::from_raw_parts(bytes, len) };
        byte_rank_sum(bytes)
    }
}
