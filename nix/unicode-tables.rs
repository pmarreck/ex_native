//! Read the pinned Unicode data directly. The compiler build needs neither
//! a host VM nor a recording of how a particular VM handled each scalar.
//! Elixir casing and identifiers follow the Elixir release. Erlang casing,
//! normalization and grapheme segmentation the OTP release's data.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::fs;
use std::ops::RangeInclusive;
use std::path::Path;

type Mapping = BTreeMap<u32, Vec<u32>>;

fn rows(path: &Path) -> Vec<Vec<String>> {
    fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .lines()
        .filter_map(|line| {
            let data = line.split('#').next().unwrap().trim();
            (!data.is_empty()).then(|| data.split(';').map(|s| s.trim().to_owned()).collect())
        })
        .collect()
}

fn hex(s: &str) -> u32 {
    u32::from_str_radix(s, 16).unwrap()
}
fn points(range: &str) -> RangeInclusive<u32> {
    let (first, last) = range.split_once("..").unwrap_or((range, range));
    assert!(hex(first) <= hex(last));
    hex(first)..=hex(last)
}

fn escaped(n: u32) -> String {
    format!("\\u{{{n:X}}}")
}
fn ch(n: u32) -> String {
    format!("'{}'", escaped(n))
}
fn table(name: &str, ty: &str, rows: impl IntoIterator<Item = String>) -> String {
    let mut out = format!("static {name}: &[{ty}] = &[\n");
    for row in rows {
        writeln!(out, "    ({row}),").unwrap();
    }
    out.push_str("];\n");
    out
}

fn mappings(ucd: &Path, column: usize, special: usize, name: &str) -> String {
    let mut map = Mapping::new();
    for row in rows(&ucd.join("UnicodeData.txt")) {
        if !row[column].is_empty() {
            map.insert(hex(&row[0]), vec![hex(&row[column])]);
        }
    }
    for row in rows(&ucd.join("SpecialCasing.txt")) {
        // Context-specific rules are handled at runtime.
        if row[4].is_empty() {
            map.insert(
                hex(&row[0]),
                row[special].split_whitespace().map(hex).collect(),
            );
        }
    }
    mapping_tables(map, name)
}

// OTP uses full, locale-independent folding. The C and F entries
// together supply the default mappings, including expansions.
fn folding(ucd: &Path) -> String {
    let mut map = Mapping::new();
    for row in rows(&ucd.join("CaseFolding.txt")) {
        match row[1].as_str() {
            "C" | "F" => {
                let targets = row[2].split_whitespace().map(hex).collect();
                assert!(map.insert(hex(&row[0]), targets).is_none());
            }
            "S" | "T" => {}
            other => panic!("unknown case folding status {other}"),
        }
    }
    mapping_tables(map, "OTP_FOLD")
}

fn mapping_tables(map: Mapping, name: &str) -> String {
    let mut singles = Vec::new();
    let mut expansions = Vec::new();
    for (point, targets) in map {
        match targets.as_slice() {
            [other] if point == *other => (),
            [other] => singles.push(format!("{}, {}", ch(point), ch(*other))),
            _ => expansions.push(format!(
                "{}, \"{}\"",
                ch(point),
                targets.into_iter().map(escaped).collect::<String>()
            )),
        }
    }
    table(&format!("{name}_SCALARS"), "(char, char)", singles)
        + &table(&format!("{name}_EXPANSIONS"), "(char, &str)", expansions)
}

fn intervals(name: &str, points: BTreeSet<u32>) -> String {
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for point in points {
        if let Some((_, last)) = ranges.last_mut()
            && *last + 1 == point
        {
            *last = point;
        } else {
            ranges.push((point, point));
        }
    }
    table(
        name,
        "(u32, u32)",
        ranges.into_iter().map(|(a, b)| format!("{a}, {b}")),
    )
}

fn greek(derived: &Path) -> String {
    let mut cased = BTreeSet::new();
    let mut ignorable = BTreeSet::new();
    for row in rows(derived) {
        match row[1].as_str() {
            "Cased" => cased.extend(points(&row[0])),
            "Case_Ignorable" => ignorable.extend(points(&row[0])),
            _ => (),
        }
    }
    // The final sigma context consumes case-ignorable characters first.
    cased.retain(|point| !ignorable.contains(point));
    intervals("CASED", cased) + &intervals("IGNORABLE", ignorable)
}

fn ranges(
    ucd: &Path,
    file: &str,
    name: &str,
    kind: &str,
    select: fn(&str) -> Option<&str>,
) -> String {
    let mut ranges = Vec::new();
    for row in rows(&ucd.join(file)) {
        if let Some(class) = select(&row[1]) {
            let (first, last) = points(&row[0]).into_inner();
            ranges.push((first, last, class.to_owned()));
        }
    }
    ranges.sort();
    assert!(ranges.windows(2).all(|r| r[0].1 < r[1].0));
    let ty = if kind.is_empty() {
        "(u32, u32)".into()
    } else {
        format!("(u32, u32, {kind})")
    };
    table(
        name,
        &ty,
        ranges.into_iter().map(|(first, last, class)| {
            if kind.is_empty() {
                format!("{first}, {last}")
            } else {
                format!("{first}, {last}, {kind}::{class}")
            }
        }),
    )
}

fn pictographs(ucd: &Path, name: &str) -> String {
    ranges(ucd, "emoji-data.txt", name, "", |c| {
        (c == "Extended_Pictographic").then_some(c)
    })
}

fn breaks(ucd: &Path) -> String {
    ranges(
        ucd,
        "GraphemeBreakProperty.txt",
        "BREAK_CLASSES",
        "BreakClass",
        |c| match c {
            "LV" | "LVT" => None,
            "Regional_Indicator" => Some("Regional"),
            "ZWJ" => Some("Joiner"),
            "CR" => Some("CarriageReturn"),
            "LF" => Some("Control"),
            _ => Some(c),
        },
    ) + &pictographs(ucd, "PICTOGRAPHS")
        + &ranges(
            ucd,
            "IndicSyllabicCategory.txt",
            "INDIC_CLASSES",
            "IndicClass",
            |c| match c {
                "Consonant" => Some(c),
                "Virama" => Some("Linker"),
                _ => None,
            },
        )
}

fn decomposition(name: &str, map: &Mapping) -> String {
    fn visit(point: u32, map: &Mapping, buffer: &mut Vec<String>) {
        if let Some(others) = map.get(&point) {
            for other in others {
                visit(*other, map, buffer);
            }
        } else {
            buffer.push(ch(point));
        }
    }
    table(
        name,
        "(char, &[char])",
        map.keys().map(|point| {
            let mut chars = Vec::new();
            visit(*point, map, &mut chars);
            format!("{}, &[{}]", ch(*point), chars.join(", "))
        }),
    )
}

fn normalization(ucd: &Path) -> String {
    let mut classes = BTreeMap::new();
    let mut canonical = Mapping::new();
    let mut compatible = Mapping::new();
    for r in rows(&ucd.join("UnicodeData.txt")) {
        let point = hex(&r[0]);
        if r[3] != "0" {
            classes.insert(point, r[3].parse::<u8>().unwrap());
        }
        let mut parts = r[5].split_whitespace();
        if r[5].starts_with('<') {
            parts.next();
            compatible.insert(point, parts.map(hex).collect());
        } else if !r[5].is_empty() {
            canonical.insert(point, parts.map(hex).collect());
        }
    }
    let exclusions: BTreeSet<_> = rows(&ucd.join("CompositionExclusions.txt"))
        .iter()
        .map(|r| hex(&r[0]))
        .collect();
    let mut composition = BTreeMap::new();
    for (&point, parts) in &canonical {
        if let [a, b] = parts.as_slice()
            && !classes.contains_key(a)
            && !classes.contains_key(&point)
            && !exclusions.contains(&point)
        {
            assert!(composition.insert((*a, *b), point).is_none());
        }
    }
    let mut out = table(
        "COMBINING_CLASS",
        "(char, u8)",
        classes.into_iter().map(|(p, c)| format!("{}, {c}", ch(p))),
    );
    out += &decomposition("CANONICAL_DECOMPOSITION", &canonical);
    compatible.extend(canonical);
    out += &decomposition("COMPATIBILITY_DECOMPOSITION", &compatible);
    out += &table(
        "CANONICAL_COMPOSITION",
        "((char, char), char)",
        composition
            .into_iter()
            .map(|((a, b), p)| format!("({}, {}), {}", ch(a), ch(b), ch(p))),
    );
    out += &pictographs(ucd, "EXTENDED_PICTOGRAPHS");
    out + &ranges(
        ucd,
        "GraphemeBreakProperty.txt",
        "GRAPHEME_EXTENSIONS",
        "",
        |c| matches!(c, "Extend" | "SpacingMark").then_some(c),
    )
}

fn categories(ucd: &Path) -> BTreeMap<u32, &'static str> {
    let mut categories = BTreeMap::new();
    let mut first = None;
    for r in rows(&ucd.join("UnicodeData.txt")) {
        let point = hex(&r[0]);
        if r[1].ends_with(", First>") {
            assert!(first.replace(point).is_none());
            continue;
        }
        assert_eq!(first.is_some(), r[1].ends_with(", Last>"));
        let range = first.take().unwrap_or(point)..=point;
        let class = match r[2].as_str() {
            "Lu" | "Lt" => "Upper",
            "Ll" | "Lm" | "Lo" | "Nl" => "Start",
            "Mn" | "Mc" | "Nd" | "Pc" => "Continue",
            _ => continue,
        };
        for code in range {
            categories.insert(code, class);
        }
    }
    assert!(first.is_none());
    let mut excluded = BTreeSet::new();
    for r in rows(&ucd.join("PropList.txt")) {
        let range = points(&r[0]);
        match r[1].as_str() {
            "Other_ID_Start" => {
                for p in range {
                    if categories.get(&p) != Some(&"Upper") {
                        categories.insert(p, "Start");
                    }
                }
            }
            "Other_ID_Continue" => {
                for p in range {
                    categories.entry(p).or_insert("Continue");
                }
            }
            "Pattern_Syntax" | "Pattern_White_Space" => excluded.extend(range),
            _ => (),
        }
    }
    let mut allowed = BTreeSet::new();
    for r in rows(&ucd.join("IdentifierType.txt")) {
        if r[1]
            .split_whitespace()
            .any(|s| matches!(s, "Recommended" | "Inclusion"))
        {
            allowed.extend(points(&r[0]));
        }
    }
    categories.retain(|p, _| *p > 127 && allowed.contains(p) && !excluded.contains(p));
    categories
}

fn identifiers(ucd: &Path) -> String {
    let aliases: BTreeMap<_, _> = rows(&ucd.join("PropertyValueAliases.txt"))
        .into_iter()
        .filter(|r| r[0] == "sc")
        .map(|r| (r[1].clone(), r[2].clone()))
        .collect();
    let categories = categories(ucd);
    let mut memberships: BTreeMap<u32, BTreeSet<String>> = BTreeMap::new();
    let mut scripts = BTreeSet::from(["Latin".to_owned()]);
    for file in ["Scripts.txt", "ScriptExtensions.txt"] {
        for r in rows(&ucd.join(file)) {
            let names: Vec<_> = r[1]
                .split_whitespace()
                .map(|s| aliases.get(s).map_or(s, String::as_str))
                .collect();
            if names.iter().any(|s| matches!(*s, "Common" | "Inherited")) {
                continue;
            }
            let mut expanded = BTreeSet::new();
            for name in names {
                expanded.insert(name.to_owned());
                // UTS #39 treats these script combinations as writing systems.
                let related: &[&str] = match name {
                    "Han" => &["Chinese", "Japanese", "Korean"],
                    "Bopomofo" => &["Chinese"],
                    "Hiragana" | "Katakana" => &["Japanese"],
                    "Hangul" => &["Korean"],
                    _ => &[],
                };
                expanded.extend(related.iter().map(|s| s.to_string()));
            }
            for (&point, _) in categories.range(points(&r[0])) {
                scripts.extend(expanded.iter().cloned());
                memberships
                    .entry(point)
                    .or_default()
                    .extend(expanded.iter().cloned());
            }
        }
    }
    assert!(scripts.len() <= 128);
    let all = u128::MAX >> (128 - scripts.len());
    let masks: BTreeMap<_, _> = scripts
        .into_iter()
        .enumerate()
        .map(|(i, s)| (s, 1u128 << i))
        .collect();
    let mut ranges: Vec<(u32, u32, &str, u128)> = Vec::new();
    for (p, category) in categories {
        // Greek mu shares the Common micro sign's spelling after normalization.
        let mask = match memberships.get(&p) {
            Some(names) if p != 0x03bc => names.iter().fold(0, |m, s| m | masks[s]),
            _ => all,
        };
        if let Some((_, last, kind, m)) = ranges.last_mut()
            && *last + 1 == p
            && *kind == category
            && *m == mask
        {
            *last = p;
        } else {
            ranges.push((p, p, category, mask));
        }
    }
    format!(
        "const ALL_SCRIPTS: u128 = {all};\nconst LATIN: u128 = {};\n",
        masks["Latin"]
    ) + &table(
        "IDENTIFIER_RANGES",
        "(u32, u32, Letter, u128)",
        ranges
            .into_iter()
            .map(|(a, b, c, m)| format!("{a}, {b}, Letter::{c}, {m}")),
    )
}

fn main() {
    let args: Vec<_> = std::env::args_os()
        .skip(1)
        .map(std::path::PathBuf::from)
        .collect();
    let [elixir, otp, derived, out] = args.as_slice() else {
        panic!("expected two UCD directories, derived properties and output directory")
    };
    fs::create_dir_all(out).unwrap();
    for (file, content) in [
        ("uppercase", mappings(elixir, 12, 3, "UPPERCASE")),
        ("lowercase", mappings(elixir, 13, 1, "LOWERCASE")),
        ("titlecase", mappings(otp, 14, 2, "TITLECASE")),
        ("otp_upper", mappings(otp, 12, 3, "OTP_UPPER")),
        ("otp_lower", mappings(otp, 13, 1, "OTP_LOWER")),
        ("otp_fold", folding(otp)),
        ("greek", greek(derived)),
        ("normalization", normalization(otp)),
        ("grapheme_break", breaks(otp)),
        ("atom_identifiers", identifiers(elixir)),
    ] {
        fs::write(out.join(format!("{file}.rs")), content).unwrap();
    }
}
