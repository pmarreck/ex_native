pub enum NormalizeError {
    Invalid { prefix: String, offset: usize },
    BadArgument,
}

const HANGUL: u32 = 0xac00;
const LEADING_JAMO: u32 = 0x1100;
const VOWEL_JAMO: u32 = 0x1161;
const TRAILING_JAMO: u32 = 0x11a7;
const LEADING_COUNT: u32 = 19;
const VOWEL_COUNT: u32 = 21;
const TRAILING_COUNT: u32 = 28;
const HANGUL_COUNT: u32 = LEADING_COUNT * VOWEL_COUNT * TRAILING_COUNT;

/// On invalid UTF-8, return the normalized valid prefix and the offset of
/// the first invalid byte. The caller retains the original suffix.
pub fn normalize(bytes: &[u8], form: Form) -> Result<String, NormalizeError> {
    match std::str::from_utf8(bytes) {
        Ok(text) => Ok(normalize_text(text, form)),
        Err(error) => {
            let offset = error.valid_up_to();
            let prefix = std::str::from_utf8(&bytes[..offset])
                .expect("UTF-8 validation identifies the valid prefix");
            if malformed_pictograph(prefix) {
                Err(NormalizeError::BadArgument)
            } else {
                Err(NormalizeError::Invalid {
                    prefix: normalize_text(prefix, form),
                    offset,
                })
            }
        }
    }
}

// OTP 28 raises badarg if the malformed suffix interrupts the pictographic
// grapheme path. Match that observable result at the Unicode API boundary.
fn malformed_pictograph(valid: &str) -> bool {
    let mut points = valid.chars().rev().peekable();
    if points.peek() == Some(&'\u{200d}') {
        points.next();
    }
    points
        .find(|point| !in_ranges(GRAPHEME_EXTENSIONS, *point))
        .is_some_and(|point| in_ranges(EXTENDED_PICTOGRAPHS, point))
}

fn in_ranges(ranges: &[(u32, u32)], point: char) -> bool {
    let point = u32::from(point);
    let index = ranges.partition_point(|&(first, _)| first <= point);
    index != 0 && point <= ranges[index - 1].1
}

pub(super) fn normalize_text(text: &str, form: Form) -> String {
    if text.is_ascii() {
        return text.to_owned();
    }

    let mappings = match form {
        Form::Nfc | Form::Nfd => CANONICAL_DECOMPOSITION,
        Form::Nfkc | Form::Nfkd => COMPATIBILITY_DECOMPOSITION,
    };
    let mut decomposed = Vec::with_capacity(text.len());
    for point in text.chars() {
        let scalar = u32::from(point);
        if (HANGUL..HANGUL + HANGUL_COUNT).contains(&scalar) {
            let index = scalar - HANGUL;
            let leading = LEADING_JAMO + index / (VOWEL_COUNT * TRAILING_COUNT);
            let vowel = VOWEL_JAMO + index / TRAILING_COUNT % VOWEL_COUNT;
            let trailing = index % TRAILING_COUNT;
            decomposed.push((hangul_scalar(leading), 0));
            decomposed.push((hangul_scalar(vowel), 0));
            if trailing != 0 {
                decomposed.push((hangul_scalar(TRAILING_JAMO + trailing), 0));
            }
        } else if let Some(mapping) = value(mappings, point) {
            decomposed.extend(mapping.iter().map(|&point| (point, class(point))));
        } else {
            decomposed.push((point, class(point)));
        }
    }

    let mut start = 0;
    for end in 0..decomposed.len() {
        if decomposed[end].1 == 0 {
            decomposed[start..end].sort_by_key(|&(_, class)| class);
            start = end + 1;
        }
    }
    decomposed[start..].sort_by_key(|&(_, class)| class);

    match form {
        Form::Nfc | Form::Nfkc => compose(decomposed).into_iter().collect(),
        Form::Nfd | Form::Nfkd => decomposed.into_iter().map(|(point, _)| point).collect(),
    }
}

fn compose(points: Vec<(char, u8)>) -> Vec<char> {
    let mut output = Vec::with_capacity(points.len());
    let mut starter = None;
    let mut previous_class = 0;
    for (point, class) in points {
        if let Some(index) = starter
            && (previous_class == 0 || previous_class < class)
            && let Some(composed) = combine(output[index], point)
        {
            output[index] = composed;
            continue;
        }
        if class == 0 {
            starter = Some(output.len());
        }
        previous_class = class;
        output.push(point);
    }
    output
}

fn class(point: char) -> u8 {
    value(COMBINING_CLASS, point).unwrap_or(0)
}

fn combine(first: char, second: char) -> Option<char> {
    let leading = u32::from(first);
    let following = u32::from(second);
    if (LEADING_JAMO..LEADING_JAMO + LEADING_COUNT).contains(&leading)
        && (VOWEL_JAMO..VOWEL_JAMO + VOWEL_COUNT).contains(&following)
    {
        let index = (leading - LEADING_JAMO) * VOWEL_COUNT + following - VOWEL_JAMO;
        return Some(hangul_scalar(HANGUL + index * TRAILING_COUNT));
    }

    if (HANGUL..HANGUL + HANGUL_COUNT).contains(&leading)
        && (leading - HANGUL).is_multiple_of(TRAILING_COUNT)
        && (TRAILING_JAMO + 1..TRAILING_JAMO + TRAILING_COUNT).contains(&following)
    {
        return Some(hangul_scalar(leading + following - TRAILING_JAMO));
    }

    value(CANONICAL_COMPOSITION, (first, second))
}

fn hangul_scalar(point: u32) -> char {
    char::from_u32(point).expect("Hangul constants produce Unicode scalars")
}

fn value<K: Ord + Copy, V: Copy>(entries: &[(K, V)], key: K) -> Option<V> {
    let index = entries.binary_search_by_key(&key, |&(key, _)| key).ok()?;
    Some(entries[index].1)
}
