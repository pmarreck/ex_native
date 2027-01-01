//! The runtime's binaries, which this module includes for its tests. Random edits
//! and reads of values in pieces have to agree with plain vectors, for each version
//! that is still there.
#[derive(Debug)]
enum RuntimeError {
    SystemLimit,
    BifArgument(&'static str),
    BinaryCopyCount,
    ArgumentRange(&'static str),
}

include!("runtime/binary.rs");
include!("runtime/binary_pieces.rs");
include!("runtime/bits.rs");
include!("runtime/bits_write.rs");
include!("runtime/binary_copy.rs");

#[test]
fn a_single_copy_releases_the_source_buffer() {
    for explicit in [false, true] {
        let bytes = crate::ExnShared::new(vec![0xff; 1 << 20]);
        let weak = crate::ExnShared::downgrade(&bytes);
        let slice = Binary::Buffer(bytes).byte_slice(123, 80);
        assert!(weak.upgrade().is_some());
        let copy = if explicit {
            binary_copy(slice, binary_copy_count(1).unwrap()).unwrap()
        } else {
            let copy = binary_copy_once(Some(slice.as_bytes())).unwrap();
            drop(slice);
            copy
        };
        assert!(weak.upgrade().is_none());
        assert_eq!(copy.as_bytes(), &[0xff; 80]);
    }
    assert!(matches!(
        binary_copy_count(-1),
        Err(RuntimeError::ArgumentRange("2nd"))
    ));
    assert!(matches!(
        binary_copy_once(None),
        Err(RuntimeError::BifArgument(
            "  * 1st argument: not a binary\n"
        ))
    ));
}

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % limit
    }

    fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.below(256) as u8).collect()
    }
}

fn append(value: Binary, more: &[u8]) -> Binary {
    let mut writer = BitWriter::from_binary(value).expect("the value is short");
    for &byte in more {
        writer
            .small_integer(i64::from(byte), 8, false)
            .expect("a byte fits");
    }
    writer.into_binary()
}

/// A place in the value, often where one piece ends and the next one starts.
fn place(value: &Binary, random: &mut Random) -> usize {
    let len = value.byte_length();
    match value.shared_pieces() {
        Some(pieces) if random.below(3) > 0 => {
            let piece = &pieces.pieces[random.below(pieces.pieces.len())];
            (piece.end - pieces.skipped)
                .saturating_sub(random.below(4))
                .min(len - 1)
        }
        _ => random.below(len),
    }
}

/// Checks the rules of the representation, and all bytes without joining them.
fn check(value: &Binary, wanted: &[u8]) {
    assert_eq!(value.byte_length(), wanted.len());
    let Some(pieces) = value.shared_pieces() else {
        assert!(value.as_bytes() == wanted);
        return;
    };
    let mut end = pieces.skipped;
    for piece in &pieces.pieces {
        assert!(piece.bytes.byte_length() > 0 && piece.bytes.shared_pieces().is_none());
        end += piece.bytes.byte_length();
        assert_eq!(piece.end, end);
    }
    assert_eq!(end - pieces.skipped, wanted.len());
    assert!(pieces.copy(0, wanted.len()) == wanted);
}

fn check_reads(value: &Binary, wanted: &[u8], random: &mut Random) {
    let view = value.bit_view();
    let model = Binary::from_buffer(wanted.to_vec());
    let model = model.bit_view();
    assert_eq!(view.bits, wanted.len() * 8);
    for _ in 0..4 {
        let width = 1 + random.below(64.min(wanted.len() * 8));
        let offset = (place(value, random) * 8 + random.below(8)).min(wanted.len() * 8 - width);
        // Whole bytes at a byte boundary have code of their own.
        let (offset, width) = match random.below(2) {
            0 if width >= 8 => (offset / 8 * 8, width / 8 * 8),
            _ => (offset, width),
        };
        let little = width.is_multiple_of(8) && random.below(2) == 0;
        let signed = random.below(2) == 0;
        assert_eq!(
            view.integer(offset, width, little, signed),
            model.integer(offset, width, little, signed),
            "{width} bits at {offset}"
        );
        let start = offset / 8;
        let text = &wanted[start..(start + 5).min(wanted.len())];
        assert!(view.matches(start * 8, text));
    }
}

fn edit(value: Binary, wanted: &[u8], random: &mut Random) -> (Binary, Vec<u8>) {
    let len = wanted.len();
    match random.below(16) {
        0 => {
            let start = place(&value, random);
            let count = random.below(len - start) + 1;
            (
                value.byte_slice(start, count),
                wanted[start..start + count].to_vec(),
            )
        }
        1 => {
            // A loop that takes bytes off the front.
            let mut value = value;
            let mut skipped = 0;
            for _ in 0..random.below(5) + 2 {
                let count = match random.below(8) {
                    0 => place(&value, random).max(1),
                    _ => 1 + random.below(200),
                };
                if skipped + count >= len {
                    break;
                }
                value.advance_match(count * 8);
                skipped += count;
            }
            (value, wanted[skipped..].to_vec())
        }
        2 if random.below(3) == 0 => {
            // The rest at a bit offset, which gives an ordinary view.
            let bits = 1 + random.below(7);
            let whole = value.bit_view().binary_slice(bits, (len - 1) * 8);
            let model = Binary::from_buffer(wanted.to_vec());
            let model = model.bit_view().binary_slice(bits, (len - 1) * 8);
            (whole, model.as_bytes().to_vec())
        }
        _ => {
            let longest = [3, 90, 700, 5000][random.below(4)];
            let count = 1 + random.below(longest);
            let more = random.bytes(count);
            (append(value, &more), [wanted, &more].concat())
        }
    }
}

#[test]
fn values_in_pieces_agree_with_plain_vectors() {
    let mut in_pieces = 0;
    for seed in 0..60 {
        let mut random = Random(seed);
        let first = random.bytes(SHORTEST_IN_PIECES + 500);
        let mut versions = vec![(Binary::from_buffer(first.clone()), first)];
        for _ in 0..120 {
            let index = random.below(versions.len());
            // Either nothing else has the value, or an older version stays.
            let (value, wanted) = if random.below(3) == 0 && versions.len() > 1 {
                versions.swap_remove(index)
            } else {
                versions[index].clone()
            };
            if random.below(20) == 0 {
                assert!(value.as_bytes() == wanted);
            }
            let (value, wanted) = edit(value, &wanted, &mut random);
            check(&value, &wanted);
            if wanted.is_empty() {
                continue;
            }
            check_reads(&value, &wanted, &mut random);
            in_pieces += usize::from(
                value
                    .shared_pieces()
                    .is_some_and(|pieces| pieces.pieces.len() > 2),
            );
            versions.push((value, wanted));
            if versions.len() > 12 {
                versions.remove(0);
            }
            for (value, wanted) in &versions {
                check(value, wanted);
            }
        }
        for (value, wanted) in &versions {
            assert!(value.as_bytes() == wanted.as_slice());
            check(value, wanted);
        }
    }
    assert!(in_pieces > 500, "only {in_pieces} values were in pieces");
}

/// Appending while the old value stays must neither copy all of it each time nor
/// make many pieces.
#[test]
fn a_shared_value_grows_in_few_pieces() {
    let mut value = Binary::from_buffer(vec![1; SHORTEST_IN_PIECES]);
    let mut new_bytes = 0;
    for _ in 0..20_000 {
        let old = value.clone();
        value = append(value, &[2; 100]);
        let pieces = value
            .shared_pieces()
            .map_or(&[][..], |pieces| &pieces.pieces);
        assert!(pieces.len() <= 16, "{} pieces", pieces.len());
        new_bytes += pieces
            .last()
            .map_or(value.byte_length(), |piece| piece.bytes.byte_length());
        assert_eq!(old.byte_length() + 100, value.byte_length());
    }
    // 2 MB in total. A copy of the value for each append would be 20 GB.
    assert!(new_bytes < 40_000_000, "{new_bytes} bytes copied");
}
