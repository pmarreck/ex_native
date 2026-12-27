use super::{Helper, References, request};

#[test]
fn application_options_need_the_property_list_module() {
    for (owner, name, arity) in [
        ("Elixir.Application", "put_env", 4),
        ("Elixir.Application", "put_all_env", 2),
        ("Elixir.Application", "delete_env", 3),
        ("application", "set_env", 4),
        ("application", "set_env", 2),
        ("application", "unset_env", 3),
    ] {
        for (args, expected) in [(arity, true), (arity - 1, false)] {
            let mut refs = References::default();
            request(&mut refs, owner, name, args);
            assert_eq!(
                refs.linked_modules.contains("proplists"),
                expected,
                "{owner}.{name}/{args}"
            );
        }
    }
}

#[test]
fn every_public_erlang_string_function_selects_its_own_helper() {
    let helper = Helper::ErlangString.compile().unwrap();
    let mut tested = 0;
    for function in helper.functions.iter().filter(|f| f.public) {
        let mut refs = References::default();
        request(&mut refs, &function.module, &function.name, function.arity);
        assert!(
            refs.helpers.contains(&Helper::ErlangString),
            "{}.{}/{}",
            function.module,
            function.name,
            function.arity
        );
        tested += 1;
    }
    assert!(tested >= 19);
}

#[test]
fn a_call_of_stream_selects_the_readers_of_enum() {
    for (module, name, arity, expected) in [
        ("Elixir.Stream", "map", 2, true),
        ("Elixir.Stream", "unfold", 2, true),
        ("Elixir.Stream", "cycle", 1, true),
        ("Elixir.Stream", "zip", 2, true),
        ("Elixir.Stream", "chunk_every", 2, true),
        ("Elixir.Enum", "map", 2, false),
        ("Elixir.Enum", "reduce", 3, false),
        ("Elixir.Enum", "zip", 2, false),
        ("Elixir.Enum", "chunk_every", 2, false),
    ] {
        let mut refs = References::default();
        request(&mut refs, module, name, arity);
        for helper in [Helper::Finite, Helper::Indexing] {
            let selected = refs.helpers.contains(&helper);
            assert_eq!(selected, expected, "{module}.{name}/{arity}");
        }
    }
}

#[test]
fn uri_string_exports_select_their_source() {
    let helper = Helper::ErlangUriString.compile().unwrap();
    let mut names = Vec::new();
    for f in helper.functions.iter().filter(|f| f.public) {
        assert_eq!(f.module, "uri_string");
        assert_eq!(f.arity, 1);
        let mut refs = References::default();
        request(&mut refs, &f.module, &f.name, f.arity);
        assert!(refs.helpers.contains(&Helper::ErlangUriString));
        names.push(f.name.as_str());
    }
    names.sort();
    assert_eq!(
        names,
        [
            "compose_query",
            "dissect_query",
            "parse",
            "percent_decode",
            "quote",
            "recompose",
            "unquote"
        ]
    );
}

#[test]
fn string_parts_select_their_own_helper() {
    let helper = Helper::ErlangStringParts.compile().unwrap();
    let mut count = 0;
    for function in helper.functions.iter().filter(|f| f.public) {
        assert_eq!(function.module, "string");
        let mut refs = References::default();
        request(&mut refs, &function.module, &function.name, function.arity);
        assert!(refs.helpers.contains(&Helper::ErlangStringParts));
        count += 1;
    }
    assert!(count >= 4);
}

#[test]
fn uri_paths_select_their_own_source() {
    let helper = Helper::ErlangUriPaths.compile().unwrap();
    let mut exports = Vec::new();
    for f in helper.functions.iter().filter(|f| f.public) {
        assert_eq!(f.module, "uri_string");
        let mut refs = References::default();
        request(&mut refs, &f.module, &f.name, f.arity);
        assert!(refs.helpers.contains(&Helper::ErlangUriPaths));
        exports.push((f.name.as_str(), f.arity));
    }
    exports.sort();
    assert_eq!(exports, [("normalize", 1), ("resolve", 2)]);
}

#[test]
fn normalize_alone_links_the_uri_parser_and_encoder() {
    let mut out = crate::direct::Compilation::default();
    let mut refs = References::default();
    request(&mut refs, "uri_string", "normalize", 1);
    out.references.push(refs);
    crate::direct::library::link(Default::default(), &mut out, false).unwrap();
    for name in ["normalize", "parse", "recompose"] {
        assert!(
            out.functions
                .iter()
                .any(|f| f.module == "uri_string" && f.name == name && f.arity == 1 && f.public),
            "{name}/1 missing"
        );
    }
}
