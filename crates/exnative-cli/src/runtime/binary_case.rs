fn ascii_case(text: &Binary, uppercase: bool) -> Binary {
    let mut bytes = text.as_bytes().to_vec();
    if uppercase {
        bytes.make_ascii_uppercase();
    } else {
        bytes.make_ascii_lowercase();
    }
    Binary::from_buffer(bytes)
}

struct GreekCase {
    cased: &'static [(u32, u32)],
    ignorable: &'static [(u32, u32)],
}

impl GreekCase {
    fn in_ranges(character: char, ranges: &[(u32, u32)]) -> bool {
        let point = u32::from(character);
        let index = ranges.partition_point(|&(_, end)| end < point);
        ranges.get(index).is_some_and(|&(start, _)| start <= point)
    }

    fn is_cased(&self, character: char) -> bool {
        Self::in_ranges(character, self.cased)
    }

    fn is_ignorable(&self, character: char) -> bool {
        Self::in_ranges(character, self.ignorable)
    }

    fn cased_prefix(&self, prefix: &[u8]) -> bool {
        std::str::from_utf8(prefix)
            .ok()
            .and_then(|prefix| {
                prefix
                    .chars()
                    .rev()
                    .find(|&point| !self.is_ignorable(point))
            })
            .is_some_and(|point| self.is_cased(point))
    }
}

fn unicode_case<const UPPERCASE: bool, const TURKIC: bool>(
    text: &Binary,
    scalars: &[(char, char)],
    expansions: &[(char, &str)],
    greek: Option<GreekCase>,
    prefix: &[u8],
) -> Binary {
    let bytes = text.as_bytes();
    if !TURKIC && bytes.is_ascii() {
        return ascii_case(text, UPPERCASE);
    }
    let mut output = Vec::with_capacity(bytes.len());
    let mut preceded_by_cased = greek
        .as_ref()
        .is_some_and(|greek| greek.cased_prefix(prefix));
    for chunk in bytes.utf8_chunks() {
        let mut chars = chunk.valid().chars().peekable();
        while let Some(character) = chars.next() {
            if let Some(greek) = &greek {
                if character == 'Σ' {
                    let followed_by_cased = preceded_by_cased
                        && chars
                            .clone()
                            .find(|&point| !greek.is_ignorable(point))
                            .is_some_and(|point| greek.is_cased(point));
                    let sigma = if preceded_by_cased && !followed_by_cased {
                        "ς"
                    } else {
                        "σ"
                    };
                    output.extend_from_slice(sigma.as_bytes());
                    preceded_by_cased = true;
                    continue;
                }
                if !greek.is_ignorable(character) {
                    preceded_by_cased = greek.is_cased(character);
                }
            }
            if TURKIC {
                match (UPPERCASE, character) {
                    (true, 'i') => {
                        output.extend_from_slice("İ".as_bytes());
                        continue;
                    }
                    (false, 'İ') => {
                        output.push(b'i');
                        continue;
                    }
                    (false, 'I') => {
                        if chars.next_if_eq(&'\u{307}').is_some() {
                            output.push(b'i');
                        } else {
                            output.extend_from_slice("ı".as_bytes());
                        }
                        continue;
                    }
                    _ => {}
                }
            }
            if let Ok(index) = scalars.binary_search_by_key(&character, |&(point, _)| point) {
                output.extend_from_slice(scalars[index].1.encode_utf8(&mut [0; 4]).as_bytes());
            } else if let Ok(index) =
                expansions.binary_search_by_key(&character, |&(point, _)| point)
            {
                output.extend_from_slice(expansions[index].1.as_bytes());
            } else {
                output.extend_from_slice(character.encode_utf8(&mut [0; 4]).as_bytes());
            }
        }
        output.extend_from_slice(chunk.invalid());
        preceded_by_cased = false;
    }
    Binary::from_buffer(output)
}
