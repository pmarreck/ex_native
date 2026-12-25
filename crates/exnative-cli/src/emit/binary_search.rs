use super::{Representation, Shape, Type};
use crate::analysis::{BinaryMatchCall, BinaryMatchKind};
use crate::emit::owned;
use crate::shapes::Repr;
use std::fmt::Write as _;

pub(super) fn binary_match(
    call: &BinaryMatchCall,
    result_ty: Type,
    representation: Representation<'_>,
) -> String {
    let all = call.kind != BinaryMatchKind::First;
    let subject = representation.project_operand("_subject_arg", call.args[0].ty, Type::Binary);
    let start = representation.project_operand("_start_arg", call.args[2].ty, Type::Integer);
    let finish = representation.project_operand("_finish_arg", call.args[3].ty, Type::Integer);

    let subject_bytes = if representation.owned_binary {
        "_subject_bin.as_bytes()"
    } else {
        "_subject_bin"
    };

    let bounds = if representation.bigint {
        "match (&_start_val, &_finish_val) { \
            (Integer::Small(_s), Integer::Small(_f)) if *_s >= 0 && *_f >= 0 && _s < _f => \
                Some((*_s as usize, *_f as usize)), \
            _ => None, \
        }"
    } else {
        "if _start_val >= 0 && _finish_val >= 0 && _start_val < _finish_val { \
            Some((_start_val as usize, _finish_val as usize)) \
        } else { \
            None \
        }"
    };

    let search = match_patterns("_patterns_arg", call.args[1].ty, all, representation);

    let tuple_expr = if representation.bigint {
        "crate::ExnShared::new((Integer::from_usize(_offset), Integer::from_usize(_length),))"
    } else {
        "crate::ExnShared::new((_offset as i64, _length as i64,))"
    };
    let missing = if all { "Vec::new()" } else { "None" };
    let shapes = representation.shapes;
    let result = match call.kind {
        BinaryMatchKind::First => {
            let found = shapes.convert(tuple_expr, call.match_tuple, result_ty);
            let nomatch = shapes.convert("\"nomatch\"", Type::ATOM, result_ty);
            format!("match _found {{ Some((_offset, _length)) => {found}, None => {nomatch}, }}")
        }
        BinaryMatchKind::All => {
            format!("List::from_values(_found.into_iter().map(|(_offset, _length)| {tuple_expr}))")
        }
        BinaryMatchKind::Split => "binary_split_at(&_subject_bin, &_found)".into(),
        BinaryMatchKind::Replace => {
            let operand = &call.args[4];
            let replacement =
                representation.project_operand("_replacement_arg", operand.ty, Type::Binary);
            let replacement = super::layout::before_else(replacement);
            format!(
                "let Some(_replacement) = {replacement} else {{ \
                    return Err(RuntimeError::BifArgument(\"\")); \
                }}; \
                binary_replace_at(&_subject_bin, &_found, _replacement.as_bytes())"
            )
        }
    };

    format!(
        "let (Some(_subject_bin), Some(_start_val), Some(_finish_val)) = ({subject}, {start}, {finish}) else {{ \
            return Err(RuntimeError::BifArgument(\"\")); \
        }}; \
        let _found = if let Some((_start, _finish)) = ({bounds}) {{ \
            let _subject: &[u8] = {subject_bytes}; \
            {search} \
        }} else {{ \
            {missing} \
        }}; \
        {result}"
    )
}

fn match_patterns(value: &str, ty: Type, all: bool, representation: Representation<'_>) -> String {
    let (search, search_single, missing) = if all {
        (
            "binary_all_matches",
            "binary_all_matches_single",
            "Vec::new()",
        )
    } else {
        ("binary_first_match", "binary_first_match_single", "None")
    };
    if let (Repr::Shape(id), Some(Shape::Union(members))) = representation.shapes.layout(ty) {
        let mut result = format!("match {value} {{ ");
        for (index, &member) in members.iter().enumerate() {
            let branch = match_patterns("_pattern_member", member, all, representation);
            write!(result, "Shape{id}::V{index}(_pattern_member) => {branch}, ").unwrap();
        }
        result.push('}');
        return result;
    }

    let bytes = if representation.owned_binary {
        "_needle.as_bytes()"
    } else {
        "*_needle"
    };

    if ty.is_binary() {
        let single_bytes = if representation.owned_binary {
            format!("{value}.as_bytes()")
        } else {
            value.to_owned()
        };
        return format!("{search_single}(_subject, {single_bytes}, _start, _finish)");
    }

    match representation.shapes.list_element(ty) {
        Some(None) => missing.into(),
        Some(Some(Type::Binary)) => format!(
            "{{ \
                if {value}.len() == 1 {{ \
                    let _needle = {value}.first_item().expect(\"checked single pattern\"); \
                    {search_single}(_subject, {bytes}, _start, _finish) \
                }} else {{ \
                    let mut _stack: [&[u8]; 8] = [&[]; 8]; \
                    if {value}.len() <= _stack.len() {{ \
                        let mut _count = 0usize; \
                        for _needle in {value}.iter() {{ \
                            _stack[_count] = {bytes}; \
                            _count += 1; \
                        }} \
                        {search}(_subject, &_stack[.._count], _start, _finish) \
                    }} else {{ \
                        let _needles: Vec<&[u8]> = {value}.iter().map(|_needle| {bytes}).collect(); \
                        {search}(_subject, &_needles, _start, _finish) \
                    }} \
                }} \
            }}"
        ),
        Some(Some(element))
            if representation
                .shapes
                .alternatives(&element)
                .iter()
                .any(|member| member.is_binary()) =>
        {
            let item = representation.project_operand(
                &owned("*_raw_needle", element, representation),
                element,
                Type::Binary,
            );
            let item = super::layout::before_else(item);
            if representation.owned_binary {
                format!(
                    "{{ \
                        let mut _owned: Vec<Binary> = Vec::with_capacity({value}.len()); \
                        for _raw_needle in {value}.iter() {{ \
                            let Some(_bin) = {item} else {{ return Err(RuntimeError::BifArgument(\"\")); }}; \
                            _owned.push(_bin); \
                        }} \
                        let _needles: Vec<&[u8]> = _owned.iter().map(|_bin| _bin.as_bytes()).collect(); \
                        {search}(_subject, &_needles, _start, _finish) \
                    }}"
                )
            } else {
                format!(
                    "{{ \
                        let mut _needles: Vec<&[u8]> = Vec::with_capacity({value}.len()); \
                        for _raw_needle in {value}.iter() {{ \
                            let Some(_bin) = {item} else {{ return Err(RuntimeError::BifArgument(\"\")); }}; \
                            _needles.push(_bin); \
                        }} \
                        {search}(_subject, &_needles, _start, _finish) \
                    }}"
                )
            }
        }
        _ => "{ return Err(RuntimeError::BifArgument(\"\")); }".into(),
    }
}

#[cfg(test)]
mod tests {
    include!("../runtime/binary_search.rs");

    fn naive_first_match(
        haystack: &[u8],
        needles: &[&[u8]],
        start: usize,
        finish: usize,
    ) -> Option<(usize, usize)> {
        let finish = finish.min(haystack.len());
        if start >= finish {
            return None;
        }
        for pos in start..finish {
            let remaining = finish - pos;
            let mut longest = 0usize;
            for &needle in needles {
                let len = needle.len();
                if len > longest && len <= remaining && &haystack[pos..pos + len] == needle {
                    longest = len;
                }
            }
            if longest > 0 {
                return Some((pos, longest));
            }
        }
        None
    }

    fn naive_all_matches(
        haystack: &[u8],
        needles: &[&[u8]],
        start: usize,
        finish: usize,
    ) -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        let mut from = start;
        while let Some((at, length)) = naive_first_match(haystack, needles, from, finish) {
            found.push((at, length));
            from = at + length;
        }
        found
    }

    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
            self.0
        }

        fn range(&mut self, upper: usize) -> usize {
            (self.next() >> 33) as usize % upper
        }
    }

    #[test]
    fn matches_naive_oracle_on_edge_and_periodic_cases() {
        type Case<'a> = (&'a [u8], &'a [&'a [u8]], usize, usize);
        let cases: &[Case<'_>] = &[
            (b"", &[b"a"], 0, 0),
            (b"abc", &[], 0, 3),
            (b"abc", &[b""], 0, 3),
            (b"abc", &[b"a"], 2, 2),
            (b"abc", &[b"a"], 3, 1),
            (
                b"GET / HTTP/1.1\r\nHost: x\r\n\r\nbody",
                &[b"\r\n\r\n"],
                0,
                31,
            ),
            (
                b"GET / HTTP/1.1\r\nHost: x\r\n\r\nbody",
                &[b"\r\n\r\n"],
                0,
                26,
            ),
            (
                b"GET / HTTP/1.1\r\nHost: x\r\n\r\nbody",
                &[b"\r\n", b"\r\n\r\n"],
                0,
                31,
            ),
            (b"ababababac", &[b"ababac"], 0, 10),
            (b"aaaaaaaaab", &[b"aaaaab"], 0, 10),
            (b"baaaaaaaaa", &[b"aaaaab"], 0, 10),
            (b"abaababaabaab", &[b"abaabaab"], 0, 13),
            (b"foobar", &[b"foo", b"foobar", b"fo"], 0, 6),
            (b"foobar", &[b"bar", b"oo", b"oob"], 0, 6),
            (b"foobar", &[b"bar", b"oo", b"oob"], 0, 4),
            (b"abcdef", &[b"bc", b"cd", b"de", b"ef"], 1, 5),
        ];
        for &(haystack, needles, start, finish) in cases {
            assert_eq!(
                binary_first_match(haystack, needles, start, finish),
                naive_first_match(haystack, needles, start, finish),
                "haystack={haystack:?} needles={needles:?} start={start} finish={finish}"
            );
            if needles.len() == 1 {
                assert_eq!(
                    binary_first_match_single(haystack, needles[0], start, finish),
                    naive_first_match(haystack, needles, start, finish),
                );
            }
        }
    }

    #[test]
    fn matches_naive_oracle_across_ten_thousand_random_inputs() {
        let mut rng = Lcg(0x5eed_cafe_1234_5678);
        for case in 0..10_000 {
            let alphabet = match case % 4 {
                0 => 2u8,
                1 => 3u8,
                2 => 8u8,
                _ => 64u8,
            };
            let hlen = rng.range(65);
            let haystack: Vec<u8> = (0..hlen).map(|_| (rng.next() as u8) % alphabet).collect();
            let count = 1 + rng.range(6);
            let owned_needles: Vec<Vec<u8>> = (0..count)
                .map(|_| {
                    let nlen = 1 + rng.range(12);
                    (0..nlen).map(|_| (rng.next() as u8) % alphabet).collect()
                })
                .collect();
            let needles: Vec<&[u8]> = owned_needles.iter().map(Vec::as_slice).collect();
            let start = if hlen == 0 { 0 } else { rng.range(hlen + 1) };
            let finish = if hlen == 0 { 0 } else { rng.range(hlen + 1) };

            let got = binary_first_match(&haystack, &needles, start, finish);
            let expected = naive_first_match(&haystack, &needles, start, finish);
            assert_eq!(got, expected, "case {case} failed");

            let all = binary_all_matches(&haystack, &needles, start, finish);
            let expected = naive_all_matches(&haystack, &needles, start, finish);
            assert_eq!(all, expected, "all matches of case {case} failed");
            let single = binary_all_matches_single(&haystack, needles[0], start, finish);
            let expected = naive_all_matches(&haystack, &needles[..1], start, finish);
            assert_eq!(single, expected, "all single matches of case {case} failed");

            let single_got = binary_first_match_single(&haystack, needles[0], start, finish);
            let single_expected = naive_first_match(&haystack, &[needles[0]], start, finish);
            assert_eq!(single_got, single_expected, "single case {case} failed");
        }
    }

    #[test]
    fn handles_large_adversarial_periodic_buffers() {
        let mut haystack = vec![b'a'; 100_000];
        haystack.push(b'b');
        let mut needle = vec![b'a'; 5_000];
        needle.push(b'b');
        assert_eq!(
            binary_first_match_single(&haystack, &needle, 0, haystack.len()),
            Some((95_000, 5_001))
        );
        let mut missing = vec![b'a'; 5_000];
        missing.push(b'c');
        assert_eq!(
            binary_first_match_single(&haystack, &missing, 0, haystack.len()),
            None
        );
    }
}
