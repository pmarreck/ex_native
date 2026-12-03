#[derive(Clone)]
struct BinaryPatternReference(crate::ExnShared<BinaryPattern>);

struct BinaryPattern {
    identity: u64,
    needles: List<Binary>,
}

fn compile_binary_pattern(
    needles: List<Binary>,
) -> Result<(&'static str, BinaryPatternReference), RuntimeError> {
    let tag = match needles.len() {
        0 => return Err(invalid_binary_pattern(1)),
        1 => "bm",
        _ => "ac",
    };
    if needles.iter().any(|needle| needle.byte_length() == 0) {
        return Err(invalid_binary_pattern(1));
    }

    use std::sync::atomic::{AtomicU64, Ordering};
    static PATTERNS: AtomicU64 = AtomicU64::new(1);
    let identity = PATTERNS
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
        .map_err(|_| RuntimeError::SystemLimit)?;
    let reference =
        BinaryPatternReference(crate::ExnShared::new(BinaryPattern { identity, needles }));
    Ok((tag, reference))
}

fn invalid_binary_pattern(argument: u8) -> RuntimeError {
    let message = if argument == 1 {
        "  * 1st argument: not a valid pattern\n"
    } else {
        "  * 2nd argument: not a valid pattern\n"
    };
    RuntimeError::BifArgument(message)
}

impl BinaryPatternReference {
    fn identity(&self) -> u64 {
        self.0.identity
    }

    fn needles(&self, tag: &str) -> Result<List<Binary>, RuntimeError> {
        let expected = if self.0.needles.len() == 1 {
            "bm"
        } else {
            "ac"
        };
        if tag != expected {
            return Err(invalid_binary_pattern(2));
        }
        Ok(self.0.needles.clone())
    }
}

impl PartialEq for BinaryPatternReference {
    fn eq(&self, other: &Self) -> bool {
        self.0.identity == other.0.identity
    }
}

impl Eq for BinaryPatternReference {}

impl PartialOrd for BinaryPatternReference {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for BinaryPatternReference {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.identity.cmp(&other.0.identity)
    }
}
