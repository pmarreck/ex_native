//! The parser oracle's recordings: one frame per corpus file, in sorted
//! corpus path order (tests/parser/oracle.exs).
//!
//! A frame is a big-endian u32 path length, the path, a status byte (0 for
//! a quoted expression, 1 for an error), a big-endian u32 payload length,
//! and the payload in the external term format.

/// One recorded parse.
pub struct Frame {
    pub name: String,
    pub status: u8,
    pub payload: Vec<u8>,
}

/// Splits a recording into frames.
pub fn read(bytes: &[u8]) -> Result<Vec<Frame>, String> {
    let mut frames = Vec::new();
    let mut offset = 0;
    let take = |count: usize, offset: &mut usize| -> Result<&[u8], String> {
        let end = offset.checked_add(count).filter(|&end| end <= bytes.len());
        let end = end.ok_or_else(|| format!("recording truncated at byte {offset}"))?;
        let slice = &bytes[*offset..end];
        *offset = end;
        Ok(slice)
    };
    while offset < bytes.len() {
        let length = u32::from_be_bytes(take(4, &mut offset)?.try_into().unwrap()) as usize;
        let name = String::from_utf8(take(length, &mut offset)?.to_vec())
            .map_err(|_| format!("frame name before byte {offset} is not UTF-8"))?;
        let status = take(1, &mut offset)?[0];
        if status > 1 {
            return Err(format!("frame {name} has status {status}"));
        }
        let length = u32::from_be_bytes(take(4, &mut offset)?.try_into().unwrap()) as usize;
        let payload = take(length, &mut offset)?.to_vec();
        frames.push(Frame {
            name,
            status,
            payload,
        });
    }
    Ok(frames)
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_frames_and_rejects_truncation() {
        let mut bytes = Vec::new();
        bytes.extend(3u32.to_be_bytes());
        bytes.extend(b"a/b");
        bytes.push(0);
        bytes.extend(2u32.to_be_bytes());
        bytes.extend([131, 106]);
        let frames = super::read(&bytes).unwrap();
        assert_eq!((frames[0].name.as_str(), frames[0].status), ("a/b", 0));
        assert_eq!(frames[0].payload, vec![131, 106]);
        assert!(super::read(&bytes[..bytes.len() - 1]).is_err());
    }
}
