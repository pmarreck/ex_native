use super::unicode_normalization::{Form, normalize_text};

/*exn:identifier tables*/

fn valid_unicode_identifier(name: &str, scripts: u128, literal_only: bool) -> bool {
    let normalized = normalize_text(&name.replace('µ', "μ"), Form::Nfc);
    // Pinned Elixir checks alias-shaped and @-containing tokens before
    // requiring NFC for ordinary identifiers.
    (literal_only || normalized == name) && (scripts != 0 || has_compatible_chunks(&normalized))
}

fn has_compatible_chunks(name: &str) -> bool {
    name.split('_').all(|chunk| {
        chunk.chars().fold(ALL_SCRIPTS, |scripts, point| {
            scripts & character(point).map_or(ALL_SCRIPTS, |(_, membership)| membership)
        }) != 0
    })
}

fn unicode_character(point: char) -> Option<(Letter, u128)> {
    if point == 'µ' {
        return Some((Letter::Start, ALL_SCRIPTS));
    }
    let point = u32::from(point);
    let index = IDENTIFIER_RANGES.partition_point(|&(first, _, _, _)| first <= point);
    let &(_, last, kind, scripts) = IDENTIFIER_RANGES.get(index.checked_sub(1)?)?;
    (point <= last).then_some((kind, scripts))
}
