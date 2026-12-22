use std::fs::File;

/// Writes up to `size` bytes from an offset of the file, and returns how many
/// the output took, or zero at the end of the file. The position of the file
/// stays. A call for the rest reads again what the output did not take.
fn copy_part(output: &mut impl Write, file: &File, offset: u64, size: usize) -> io::Result<usize> {
    let mut buffer = [0; 64 * 1024];
    let size = size.min(buffer.len());
    match read_at(file, &mut buffer[..size], offset)? {
        0 => Ok(0),
        count => output.write(&buffer[..count]),
    }
}

#[cfg(unix)]
fn read_at(file: &File, buffer: &mut [u8], offset: u64) -> io::Result<usize> {
    std::os::unix::fs::FileExt::read_at(file, buffer, offset)
}

#[cfg(windows)]
fn read_at(mut file: &File, buffer: &mut [u8], offset: u64) -> io::Result<usize> {
    use std::io::{Seek, SeekFrom};
    // This read moves the position.
    let position = file.stream_position()?;
    let count = std::os::windows::fs::FileExt::seek_read(file, buffer, offset);
    file.seek(SeekFrom::Start(position))?;
    count
}
