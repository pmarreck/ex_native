mod normalize;

use normalize::{Form, NormalizeError, normalize};
use std::collections::HashSet;
use std::io::{self, BufRead};

const FORMS: [Form; 4] = [Form::Nfc, Form::Nfd, Form::Nfkc, Form::Nfkd];
const UNICODE_SCALARS: usize = 1_112_064;

fn main() -> io::Result<()> {
    let mut covered = HashSet::new();
    for line in io::stdin().lock().lines() {
        let point = line?.parse().expect("recorded Unicode scalar number");
        assert!(covered.insert(char::from_u32(point).expect("Unicode scalar")));
    }

    let mut checked = 0;
    for point in (0..=0x10ffff).filter_map(char::from_u32) {
        if covered.contains(&point) {
            continue;
        }
        // NormalizationTest's second invariant maps every other assigned scalar
        // to itself. Apply the same identity to unassigned scalar values.
        let mut buffer = [0; 4];
        let text: &str = point.encode_utf8(&mut buffer);
        for form in FORMS {
            match normalize(text.as_bytes(), form) {
                Ok(actual) => {
                    assert_eq!(actual, text, "{form:?} changed U+{:04X}", u32::from(point))
                }
                Err(NormalizeError::Invalid { prefix, offset }) => {
                    panic!("{form:?} rejected {point:?} at {offset} after {prefix:?}")
                }
                Err(NormalizeError::BadArgument) => panic!("{form:?} rejected {point:?}"),
            }
        }
        checked += 1;
    }

    assert_eq!(checked + covered.len(), UNICODE_SCALARS);
    let comparisons = checked * FORMS.len();
    println!("{comparisons} additional scalar identity checks, {UNICODE_SCALARS} scalars covered");
    Ok(())
}
