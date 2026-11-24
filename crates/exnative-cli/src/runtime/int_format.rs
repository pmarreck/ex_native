fn format_small_integer(value: i64, radix: u32) -> Binary {
    const DIGITS: &[u8; 36] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let mut buffer = [0u8; 65];
    let mut index = buffer.len();
    let radix = u64::from(radix);
    let mut magnitude = value.unsigned_abs();
    loop {
        index -= 1;
        buffer[index] = DIGITS[(magnitude % radix) as usize];
        magnitude /= radix;
        if magnitude == 0 {
            break;
        }
    }
    if value < 0 {
        index -= 1;
        buffer[index] = b'-';
    }
    Binary::Owned(buffer[index..].into())
}
