use exnative_syntax::diff::elixir_like;
use exnative_syntax::term::Term;

use super::{Attributes, escape, linify};

fn shown(term: &Term) -> String {
    elixir_like(term)
}

fn kw(pairs: Vec<(&str, Term)>) -> Term {
    Term::keywords(pairs)
}

#[test]
fn a_read_uses_the_attribute_and_a_set_again_leaves_it_unread() {
    let mut attributes = Attributes::default();
    attributes.put("x", Term::int(1), 3);
    assert_eq!(attributes.read("x"), Some(Term::int(1)));
    assert_eq!(attributes.set["x"].1, None);
    attributes.put("x", Term::int(2), 5);
    assert_eq!(attributes.set["x"].1, Some(5));
    assert_eq!(attributes.warned, vec!["x".to_owned()]);
    assert_eq!(attributes.read("never"), None);
}

#[test]
fn moduledoc_reads_as_nil_before_it_is_set_and_never_warns() {
    let mut attributes = Attributes::default();
    assert_eq!(attributes.read("moduledoc"), Some(Term::atom("nil")));
    attributes.put("moduledoc", Term::atom("false"), 2);
    assert!(attributes.warned.is_empty());
}

#[test]
fn compile_reads_its_values_latest_first_and_keeps_them_in_order_set() {
    let mut attributes = Attributes::default();
    assert_eq!(attributes.read("compile"), Some(Term::list(vec![])));
    let inline = Term::tuple(vec![
        Term::atom("inline"),
        kw(vec![
            ("f", Term::int(0)),
            ("g", Term::int(1)),
            ("h", Term::int(0)),
        ]),
    ]);
    attributes.put(
        "compile",
        Term::list(vec![Term::atom("debug_info"), inline]),
        2,
    );
    attributes.put("compile", Term::atom("report"), 3);
    let read = attributes.read("compile").unwrap();
    assert!(shown(&read).starts_with("[:report"), "{}", shown(&read));
    let defined =
        |name: &str, arity: usize| matches!((name, arity), ("f", 0) | ("g", 1) | ("h", 0));
    let opts = attributes
        .compile_opts(defined, &[("h".to_owned(), 0)])
        .unwrap();
    assert_eq!(
        shown(&opts),
        shown(&Term::list(vec![
            Term::atom("debug_info"),
            Term::tuple(vec![
                Term::atom("inline"),
                kw(vec![("g", Term::int(1)), ("f", Term::int(0))]),
            ]),
            Term::atom("report"),
        ]))
    );
}

#[test]
fn inlining_a_function_the_module_does_not_define_is_declined() {
    let mut attributes = Attributes::default();
    let inline = Term::tuple(vec![Term::atom("inline"), kw(vec![("f", Term::int(0))])]);
    attributes.put("compile", inline, 2);
    assert!(attributes.compile_opts(|_, _| false, &[]).is_err());
}

#[test]
fn the_escape_marks_only_its_outermost_node_generated() {
    let three = Term::tuple(vec![Term::int(1), Term::int(2), Term::int(3)]);
    assert_eq!(
        shown(&escape(&three).unwrap()),
        "{:{}, [generated: :true], [1, 2, 3]}"
    );
    let pair = Term::tuple(vec![Term::atom("ok"), Term::Map(vec![])]);
    assert_eq!(shown(&escape(&pair).unwrap()), "{:ok, {:%{}, [], []}}");
}

#[test]
fn a_map_escapes_its_pairs_in_term_order() {
    let map = Term::Map(vec![
        (
            Term::tuple(vec![Term::int(1), Term::int(2)]),
            Term::atom("t"),
        ),
        (Term::int(1), Term::atom("i")),
        (Term::Float(1.0), Term::atom("f")),
    ]);
    assert_eq!(
        shown(&escape(&map).unwrap()),
        "{:%{}, [generated: :true], [{1.0, :f}, {1, :i}, {{1, 2}, :t}]}"
    );
}

#[test]
fn an_improper_list_escapes_its_tail_with_a_bar() {
    let improper = Term::List {
        items: vec![Term::int(1), Term::int(2)],
        tail: Some(Box::new(Term::int(3))),
    };
    assert_eq!(shown(&escape(&improper).unwrap()), "[1, {:|, [], [2, 3]}]");
}

#[test]
fn a_bitstring_escapes_its_leading_bits_and_its_bytes() {
    // <<1::4>>, and <<0xAB, 0xC::4>>: leading 0b1010, then 0b1011_1100.
    let short = Term::BitBinary {
        bytes: vec![0x10],
        bits: 4,
    };
    assert_eq!(
        shown(&escape(&short).unwrap()),
        "{:<<>>, [generated: :true], [{:::, [], [1, {:size, [], [4]}]}, {:::, [], [\"\", {:binary, [], :nil}]}]}"
    );
    let long = Term::BitBinary {
        bytes: vec![0xAB, 0xC0],
        bits: 4,
    };
    let escaped = shown(&escape(&long).unwrap());
    assert!(escaped.contains("[10, {:size, [], [4]}]"), "{escaped}");
    assert!(
        escaped.contains("<<188>>") || escaped.contains("[188]"),
        "{escaped}"
    );
}

#[test]
fn a_struct_is_declined() {
    let map = Term::Map(vec![(Term::atom("__struct__"), Term::atom("Elixir.R"))]);
    assert!(escape(&map).is_err());
}

#[test]
fn linify_gives_each_node_the_line_unless_it_has_one() {
    let escaped = escape(&Term::List {
        items: vec![
            Term::Map(vec![]),
            Term::tuple(vec![Term::int(1), Term::int(2), Term::int(3)]),
        ],
        tail: None,
    })
    .unwrap();
    assert_eq!(
        shown(&linify(&escaped, 7)),
        "[{:%{}, [line: 7], []}, {:{}, [line: 7], [1, 2, 3]}]"
    );
    let marked = escape(&Term::tuple(vec![Term::int(1), Term::int(2), Term::int(3)])).unwrap();
    assert_eq!(
        shown(&linify(&marked, 7)),
        "{:{}, [line: 7, generated: :true], [1, 2, 3]}"
    );
}

#[test]
fn external_resources_accumulate_but_only_the_supplied_loader_can_read_them() {
    use crate::state::{Env, Loader};
    use std::rc::Rc;

    let mut attrs = Attributes::default();
    attrs.put("external_resource", Term::binary("first"), 1);
    attrs.put("external_resource", Term::binary("second"), 2);
    assert_eq!(
        attrs.read("external_resource"),
        Some(Term::list(vec![
            Term::binary("second"),
            Term::binary("first")
        ]))
    );
    assert!(attrs.warned.is_empty());

    let mut env = Env::new("resources.ex");
    let read = |path| {
        Term::call(
            Term::call(
                Term::atom("."),
                kw(vec![]),
                Term::list(vec![Term::atom("Elixir.File"), Term::atom("read!")]),
            ),
            kw(vec![]),
            Term::list(vec![Term::list(vec![Term::binary(path)])]),
        )
    };
    assert!(super::run("Elixir.Resources", &env, &read("first")).is_err());
    env.loader = Some(Loader(Rc::new(|path| {
        (path == "first").then(|| "resource contents".into())
    })));
    assert!(super::run("Elixir.Resources", &env, &read("second")).is_err());
    assert_eq!(
        super::run("Elixir.Resources", &env, &read("first"))
            .unwrap()
            .to_term(),
        Some(Term::binary("resource contents"))
    );
}
