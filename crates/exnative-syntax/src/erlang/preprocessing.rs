use super::module;
use crate::diff::elixir_like;

fn read(body: &str) -> String {
    let source = format!("-module('my.app').\n{body}");
    elixir_like(&module(&source).unwrap().forms)
}

#[test]
fn expand_on_use_inside_attributes_patterns_and_nested_expressions() {
    let forms = read(
        r#"
-define(EXPORT, [run/1]).
-export(?EXPORT).
-define(PAIR(K,V), {K, V}).
-define(ID(X), X).
-define(DOUBLE(X), 2 * X).
-define(RESULT, ?PAIR(?MODULE, ?VALUE)).
-define(VALUE, 16#2A).
run(?PAIR(left, N)) ->
    {?ID(?ID(?RESULT)), ?DOUBLE(N + 3), '?VALUE', "?VALUE"}."#,
    );
    assert!(forms.contains("my.app") && forms.contains("42"), "{forms}");
    assert!(forms.contains("?VALUE"));
    assert!(forms.contains(":def,"));
}

#[test]
fn choose_conditional_forms_overload_and_undefine_in_order() {
    let forms = read(
        r#"
-ifdef(NOT_SET).
-ifdef(MODULE).
-define(A, ?MISSING).
-else.
not_an_attribute().
-endif.
-else.
-define(A, plain).
-define(A(), zero).
-define(A(X), {one, X}).
-define(A(X,Y), {two, X, Y}).
-endif.
first() -> {?A, ?A(), ?A(1), ?A(#{a=>1,b=>2}, case x of x -> a, b end)}.
-undef(A).
-ifndef(A).
-define(A, changed).
-endif.
last() -> ?A."#,
    );
    for value in ["plain", "zero", "one", "two", "changed"] {
        assert!(forms.contains(value), "{forms}");
    }
    assert!(!forms.contains("not_an_attribute"));
}

#[test]
fn stop_at_invalid_directives_and_macro_uses() {
    for (source, problem) in [
        ("-define(A, x). -define(A, y).", "redefined"),
        ("-define(MODULE, x).", "predefined"),
        ("-define(A(X,X), X).", "duplicate"),
        ("-define(A(X), X). f()->?A().", "arity"),
        ("-define(A,?B). -define(B,?A). f()->?A.", "recursive"),
        ("-define(A, x). -undef(A). f()->?A.", "undefined"),
        ("-ifdef(X). -else. -else. -endif.", "else"),
        ("-else.", "else"),
        ("-endif.", "endif"),
        ("-ifndef(X).", "endif"),
        ("-define(A(X), X). f()->?A({1,2).", "delimiter"),
    ] {
        let error = module(&format!("-module(test).\n{source}")).unwrap_err();
        assert!(
            error.starts_with("2:") && error.contains(problem),
            "{source} produced {error}"
        );
    }
}

#[test]
fn resolve_only_active_headers_and_share_definitions_in_order() {
    let mut visits = vec![];
    let source = r#"-module(headers).
-include_lib("dep/include/outer.hrl").
-include_lib("dep/include/outer.hrl").
-ifdef(DISABLED).
-include("missing.hrl").
-endif.
value() -> {?HERE, #item{}}."#;
    let parsed = super::module_with_headers(source, None, |parent, path, library| {
        visits.push(path.to_owned());
        let body = match (parent, path, library) {
            (None, "dep/include/outer.hrl", true) => {
                r#"
-ifndef(OUTER).
-define(OUTER, true).
-include("inner.hrl").
-record(item, {id = ?N}).
-endif."#
            }
            (Some("dep/include/outer.hrl"), "inner.hrl", false) => {
                "-define(N, 101). -define(HERE, {?MODULE, ?LINE})."
            }
            other => panic!("unexpected header request {other:?}"),
        };
        Ok((path.to_owned(), body.to_owned()))
    })
    .unwrap();
    assert_eq!(
        visits,
        [
            "dep/include/outer.hrl",
            "inner.hrl",
            "dep/include/outer.hrl"
        ]
    );
    let explicit =
        module("-module(headers).\n\n\n\n\n\nvalue() -> {{headers,7},{item,101}}.").unwrap();
    let forms = elixir_like(&parsed.forms);
    assert!(forms.contains("101"), "{forms}");
    assert!(
        forms.contains("headers, 7"),
        "{forms} vs {}",
        elixir_like(&explicit.forms)
    );
}

#[test]
fn header_diagnostics_name_the_source_and_stop_recursive_includes() {
    let source = r#"-module(test). -include("x.hrl")."#;
    for (body, reason) in [
        (r#"-include("x.hrl")."#, "depth exceeded"),
        ("-ifndef(A).", "missing -endif"),
        ("f() -> ?MISSING.", "undefined Erlang macro"),
        ("f() -> #missing{}.", "unknown record"),
    ] {
        let error =
            super::module_with_headers(source, None, |_, path, _| Ok((path.into(), body.into())))
                .unwrap_err();
        assert!(
            error.contains("x.hrl:1:") && error.contains(reason),
            "{error}"
        );
    }
}

#[test]
fn multiline_strings_keep_literal_backslashes_and_count_physical_lines() {
    let actual = read(
        r#"-define(TEXT(X), X).
f() -> {?TEXT("""
  a\n
  b

  c
  """), ?LINE}."#,
    );
    let expected = read("-define(TEXT(X), X).\nf() -> {[97,92,110,10,98,10,10,99], 8}.");
    assert_eq!(actual, expected);
    for (body, reason) in [
        ("bad\n", "whitespace"),
        ("\n  a\n b\n  ", "indentation"),
        ("\n  a\n \n  ", "indentation"),
        ("\n  a\n\t", "indentation"),
        ("\n a", "unterminated"),
    ] {
        let text = format!("-module(test).\nf() -> \"\"\"{body}\"\"\".");
        let error = module(&text).unwrap_err();
        assert!(error.contains(reason), "{text} produced {error}");
    }
}

#[test]
fn adjacent_erl_strings_use_the_escape_rules_of_each_literal() {
    let actual = read(
        r#"f() -> "a\n" """
b\n
""" "c"."#,
    );
    assert_eq!(actual, read("f() -> [97,10,98,92,110,99]."));
}

#[test]
fn release_branches_use_the_target_and_skip_inactive_tests() {
    let src = r#"-module(test).
-define(MIN, 27).
-if(?OTP_RELEASE > 28).
-define(TAG, future).
-elif(?OTP_RELEASE >= ?MIN).
-define(TAG, current).
-elif(?OTP_RELEASE =:= 26).
-define(TAG, previous).
-else.
-define(TAG, older).
-endif.
-if(true).
f() -> {?TAG, ?OTP_RELEASE}.
-elif(?UNDEFINED).
bad.
-endif."#;
    for (release, tag) in [
        ("29", "future"),
        ("28", "current"),
        ("27", "current"),
        ("26", "previous"),
        ("25", "older"),
    ] {
        let m = super::module_with_headers(src, Some(release), |_, _, _| unreachable!()).unwrap();
        let actual = elixir_like(&m.forms);
        assert!(actual.contains(&format!(":{tag}, {release}")), "{actual}");
    }
    for bad in [
        "-if(foo()). -endif.",
        "-elif(true).",
        "-if(false). -else. -elif(false). -endif.",
    ] {
        assert!(module(&format!("-module(test). {bad}")).is_err());
    }
}

#[test]
fn typed_record_fields_keep_defaults_and_layout() {
    let actual = read(
        "-record(item, {id = 42 :: integer() | '_', value :: provider:item() | '_'}).\nf() -> #item{}.",
    );
    assert_eq!(
        actual,
        read("-record(item, {id = 42, value}).\nf() -> #item{}.")
    );
    for field in [
        "x ::",
        "x :: provider:item",
        "x :: unknown_type()",
        "x :: atom() |",
        "x :: number(42)",
        "x : : atom()",
    ] {
        let source = format!("-module(test). -record(item, {{{field}}}).");
        assert!(module(&source).is_err(), "{source}");
    }
}

#[test]
fn record_indices_follow_the_tag_and_fail_on_unknown_fields() {
    let prefix = "-record(entry, {a, b}).\n";
    assert_eq!(
        read(&format!("{prefix}f() -> {{#entry.a, #entry.b}}.")),
        read(&format!("{prefix}f() -> {{2, 3}}."))
    );
    for (expr, reason) in [
        ("#absent.a", "unknown record absent"),
        ("#entry.c", "unknown record field"),
        ("R#entry.missing", "unknown record field"),
    ] {
        let error = module(&format!("-module(test).\n{prefix}f(R) -> {expr}.")).unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn caller_macros_use_the_enclosing_expanded_function_head() {
    let parse = |forms: &str| super::module(&format!("-module(test).\n{forms}"));
    for (source, expected) in [
        (
            "-define(N, f). ?N(A) -> {?FUNCTION_NAME,?FUNCTION_ARITY}.",
            "f(A) -> {f,1}.",
        ),
        ("h() -> ?FUNCTION_ARITY + 1.", "h() -> 0 + 1."),
        (
            "f(<<A:8, B/binary>>, C) when A > 0 -> ?FUNCTION_ARITY.",
            "f(<<A:8, B/binary>>, C) when A > 0 -> 2.",
        ),
        ("f(?FUNCTION_NAME,?FUNCTION_ARITY) -> ok.", "f(f,2) -> ok."),
        (
            "f(1,2) -> yes; ?FUNCTION_NAME(_,_) -> {?FUNCTION_NAME,?FUNCTION_ARITY}.",
            "f(1,2) -> yes; f(_,_) -> {f,2}.",
        ),
        (
            "-define(P, {X,Y},[Z]). f(?P) -> {?FUNCTION_NAME, ?FUNCTION_ARITY}.",
            "-define(P, {X,Y},[Z]). f(?P) -> {f,2}.",
        ),
        (
            "f(A,B) -> fun(_) -> {?FUNCTION_NAME,?FUNCTION_ARITY} end.",
            "f(A,B) -> fun(_) -> {f,2} end.",
        ),
        (
            "-define(INFO, {?FUNCTION_NAME, ?FUNCTION_ARITY}). f() -> ?INFO.\ng(X) -> ?INFO.",
            "-define(INFO, {f,0}). f() -> ?INFO.\ng(X) -> {g,1}.",
        ),
    ] {
        let mut parsed = parse(source).unwrap();
        let mut expected = parse(expected).unwrap();
        assert_eq!(parsed.definitions, expected.definitions);
        super::clear_columns(&mut parsed.forms);
        super::clear_columns(&mut expected.forms);
        assert_eq!(parsed.forms, expected.forms);
    }
    assert!(parse("-record(r,{id=?FUNCTION_NAME}).").is_err());
}

#[test]
fn quoted_caller_keeps_its_spelling_before_head_validation() {
    use super::{lex::tokens, macros};
    let source = "-module(m). 'Weird'() -> ?FUNCTION_NAME.";
    let input = tokens(source).unwrap();
    let lines = macros::line_numbers(&input);
    let storage = macros::storage(&input);
    let expanded = macros::preprocess(
        &input,
        &lines,
        &storage,
        None,
        None,
        &mut |_, _, _| unreachable!(),
    )
    .unwrap();
    assert_eq!(expanded[expanded.len() - 3].text, "'Weird'");
    assert!(
        super::module(source)
            .unwrap_err()
            .contains("unsupported Erlang function head")
    );
}

#[test]
fn file_macros_belong_to_the_invocation_not_the_definition() {
    let source = "-module(m). -include(\"h.hrl\"). f() -> {?PATH, ?FILE}.";
    let parsed = super::module_at(source, Some("src/a\"b.erl"), None, |_, _, _| {
        Ok((
            "dir\\h.hrl".into(),
            "-define(PATH,?FILE). h() -> ?FILE.".into(),
        ))
    })
    .unwrap();
    let explicit = super::module(
        r#"-module(m). h() -> "dir\\h.hrl". f() -> {"src/a\"b.erl", "src/a\"b.erl"}."#,
    )
    .unwrap();
    let (mut actual, mut expected) = (parsed.forms, explicit.forms);
    super::clear_columns(&mut actual);
    super::clear_columns(&mut expected);
    assert_eq!(actual, expected);
}

#[test]
fn caller_arity_is_bounded_and_file_requires_an_identity() {
    for n in [255, 256] {
        let arguments = vec!["_"; n].join(",");
        let parsed = module(&format!("-module(m). f({arguments}) -> ?FUNCTION_ARITY."));
        if n == 255 {
            let explicit = module(&format!("-module(m). f({arguments}) -> 255.")).unwrap();
            assert_eq!(parsed.unwrap().forms, explicit.forms);
        } else {
            assert!(parsed.unwrap_err().contains("invalid function arity"));
        }
    }
    assert!(
        module("-module(m). f() -> ?FILE.")
            .unwrap_err()
            .contains("source filename")
    );
}
