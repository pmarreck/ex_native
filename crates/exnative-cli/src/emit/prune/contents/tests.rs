use super::*;
use crate::emit::prune::{edited, tokens};

/// The source after the pass, over types that own memory, a socket and a
/// union that compares its contents.
fn left(unions: &str, code: &str) -> String {
    let source = format!("{unions}\n{code}");
    let result = edited(&source, &unread(&source, &tokens::read(&source)));
    assert_eq!(source.lines().count(), result.lines().count());
    result
}

/// `Shape1` has a copied value and one that owns memory. The locals `c`, `d`
/// and `t` come from `Shape3`, whose fields have the types of these.
const REST: &str = "type Shape2 = crate::ExnShared<(Binary, List<Integer>, )>;\n#[derive(Clone)]\nenum Shape3 {\n    V0(Shape4),\n    V1(Shape2),\n    V2(&'static str),\n}\ntype Shape4 = crate::ExnShared<(&'static str, Shape2, (NativeMap<i64, i64>, Shape2, ), )>;\ntype Shape5 = crate::ExnShared<(i64, )>;\nstruct Wrapper;\nimpl std::ops::Deref for Wrapper { type Target = Shape2; fn deref(&self) -> &Shape2 { log() } }";

fn unions(first: &str, second: &str) -> String {
    format!("#[derive(Clone)]\nenum Shape1 {{\n    V0{first},\n    V1{second},\n}}\n{REST}")
}

fn text() -> String {
    unions("(&'static str)", "(Shape2)")
}

/// Code with the three locals, each of which it reads otherwise too.
fn arms(code: &str) -> String {
    format!(
        "match z {{ Shape3::V0(c) => {{ f(c); match y {{ Shape3::V1(d) => {{ f(d); match x {{ Shape3::V2(t) => {{ f(t); {code} }} }} }} }} }} }}"
    )
}

fn goes(code: &str, expected: &str) {
    let result = left(&text(), &arms(code));
    assert_eq!(result, format!("{}\n{}", unions("", ""), arms(expected)));
}

fn is_same(unions: &str, code: &str) {
    assert_eq!(left(unions, code), format!("{unions}\n{code}"));
}

/// What one variant is made from decides about it alone.
fn stays(variant: &str, made: &str) {
    is_same(
        &text(),
        &arms(&format!(
            "let a = Shape1::{variant}({made}); match a {{ Shape1::{variant}(_) => 1, _ => 2 }}"
        )),
    );
}

#[test]
fn a_content_that_nothing_opens_goes() {
    let read = "match a { Shape1::V0(_) => 1, Shape1::V1(_) => 2 }";
    let left = "match a { Shape1::V0 => 1, Shape1::V1 => 2 }";
    for (text, owned) in [
        ("\"x\"", "c.1.clone()"),
        ("c.0", "c.2.1.clone()"),
        ("t", "d.clone()"),
        ("t.clone()", "(*d).clone()"),
    ] {
        goes(
            &format!("let a = Shape1::V0({text}); f(Shape1::V1({owned})); {read}"),
            &format!("let a = Shape1::V0; f(Shape1::V1); {left}"),
        );
    }
}

#[test]
fn a_pattern_that_opens_one_keeps_it() {
    for pattern in [
        "match a { Shape1::V1(b) => f(b), _ => 2 }",
        "match a { Shape1::V1(ref b) => f(b), _ => 2 }",
        "match (a, 1) { (Shape1::V1(_b), _) => 1, _ => 2 }",
        "if let Some(Shape1::V1(b)) = a { f(b) }",
        "let Shape1::V1(_b) = a else { return };",
        "matches!(a, Some(Shape1::V1(_b)))",
        "for Shape1::V1(_b) in a {}",
        "f(|Shape1::V1(_b)| 1)",
        "match a { Shape1::V1(_b) if c => 1, _ => 2 }",
        "match a { Shape1::V1(_b) | Shape1::V1(_b) => 1, _ => 2 }",
    ] {
        let code = format!("let a = Shape1::V1(d.clone()); {pattern}");
        assert_eq!(
            left(&text(), &code),
            format!("{}\n{code}", text()),
            "{pattern}"
        );
    }
    // A text in a pattern compares the content.
    let code = "let a = Shape1::V0(\"x\"); match a { Shape1::V0(\"x\") => 1, _ => 2 }";
    assert_eq!(left(&text(), code), format!("{}\n{code}", text()));
}

#[test]
fn what_can_fail_or_act_stays() {
    for made in [
        "c[3].clone()",
        "f()",
        "f()?",
        "d.next().clone()",
        "d.b.clone()",
        "d.clone().clone()",
        "c.clone().1",
        "d.to_owned()",
        "{ f(); d.clone() }",
        "return 1",
        "(*f()).clone()",
        "(**d).clone()",
        "(*c.1).clone()",
        "self.1.clone()",
        "&d",
        // It would be released at another time.
        "d",
        "c.1",
        // The type of the place is another one, so other code could run.
        "c.clone()",
        "c.0.clone()",
        "c.2.clone()",
        "c.2.0.clone()",
        "c.3.clone()",
        "d.1.clone()",
        "t.1.clone()",
        // No pattern tells the type of these.
        "e.clone()",
        "_e.1.clone()",
        "(*_e).clone()",
        "CONST.clone()",
    ] {
        stays("V1", made);
    }
    for made in [
        "c.0[0]",
        "e",
        "_e",
        "e.0",
        "CONST",
        "c.1",
        "(*e).clone()",
        "&t",
        "-1",
        "f(\"x\")",
    ] {
        stays("V0", made);
    }
}

#[test]
fn another_local_with_the_same_name_is_no_proof() {
    for code in [
        "let c = wrap(c); let a = Shape1::V1(c.1.clone());",
        "let mut c = wrap(); let a = Shape1::V1(c.1.clone());",
        "let (c, _) = wrap(); let a = Shape1::V1(c.1.clone());",
        "let a = f(|c| Shape1::V1(c.1.clone()));",
        "let a = f(|c: Wrapper| Shape1::V1(c.1.clone()));",
        "if let Some(c) = wrap() { a = Shape1::V1(c.1.clone()) }",
        "let a = match wrap() { Some(c) => Shape1::V1(c.1.clone()), _ => b };",
        "for c in wrap() { a = Shape1::V1(c.1.clone()) }",
        "let a = match wrap() { c @ Some(_) => Shape1::V1(c.1.clone()), _ => b };",
    ] {
        let code = format!(
            "match z {{ Shape3::V0(c) => {{ {code} match a {{ Shape1::V1(_) => 1, _ => 2 }} }} }}"
        );
        is_same(&text(), &code);
    }
    // An arm of its own tells the type again.
    let code = "match z { Shape3::V0(c) => match c.1 { Shape3::V1(c) => Shape1::V1(c.clone()) } }";
    assert!(left(&text(), code).contains("Shape3::V1(c) => Shape1::V1(c.clone())"));
}

#[test]
fn a_constant_in_a_pattern_is_no_local() {
    let unions = "#[derive(Clone)]\nenum Shape1 {\n    V0(bool),\n    V1(i64),\n}";
    for (made, pattern) in [
        ("false", "true"),
        ("true", "false"),
        ("LIMIT", "LIMIT"),
        ("true", "LIMIT"),
    ] {
        is_same(
            unions,
            &format!(
                "let a = Shape1::V0({made}); match a {{ Shape1::V0({pattern}) => 1, _ => 2 }}"
            ),
        );
    }
    is_same(
        unions,
        "let a = Shape1::V1(1); match a { Shape1::V1(1) => 1, _ => 2 }",
    );
    is_same(
        unions,
        "let a = Shape1::V1(1); match a { Shape1::V1(ONE) => 1, _ => 2 }",
    );
    // A name in small letters can be one as well, and Rust only warns.
    let code = "let a = Shape1::V0(false); let b = Shape1::V1(1); match a { Shape1::V0(flag) => 1, Shape1::V1(_) => 2 }";
    let first = "Shape1::V0(false)";
    for declared in [
        "const flag: bool = true;",
        "static flag: bool = true;",
        "static mut flag: bool = true;",
        "mod m { pub const flag: bool = true; } use m::flag;",
        "const FLAG: bool = true; use FLAG as flag;",
        "struct flag;",
    ] {
        // Only the variant that is compared stays.
        let result = left(&format!("{unions}\n{declared}"), code);
        assert!(
            result.contains(first) && result.contains("Shape1::V0(flag)"),
            "{declared}"
        );
        assert!(result.contains("let b = Shape1::V1;"), "{declared}");
    }
    // The name of a local that nothing reads is no reason to keep it.
    let result = left(&format!("{unions}\nconst other: bool = true;"), code);
    assert!(result.contains("let a = Shape1::V0;") && !result.contains(first));
    // With an ignored content, the same values go.
    let code = "let a = Shape1::V0(true); let b = Shape1::V1(1i64); match a { Shape1::V0(_) => 1, Shape1::V1(_) => 2 }";
    let result = left(unions, code);
    assert!(result.contains(
        "let a = Shape1::V0; let b = Shape1::V1; match a { Shape1::V0 => 1, Shape1::V1 => 2 }"
    ));
}

#[test]
fn only_memory_goes() {
    let union = |content: &str, more: &str| {
        format!(
            "#[derive(Clone)]\nenum Shape1 {{\n    V0({content}),\n}}\nenum Shape9 {{\n    V0({content}),\n}}\n{more}"
        )
    };
    let code = "match z { Shape9::V0(b) => { f(b); let a = Shape1::V0(b.clone()); match a { Shape1::V0(_) => 1 } } }";
    for (content, more) in [
        ("actor_runtime::tcp::TcpSocket", ""),
        ("Socket", ""),
        ("RegexCode", ""),
        ("actor_runtime::Pid<ActorMessage>", ""),
        (
            "Shape2",
            "type Shape2 = crate::ExnShared<(Binary, RawFile, )>;",
        ),
        (
            "Shape2",
            "type Shape2 = List<Shape3>;\nstruct Shape3(Socket);",
        ),
        (
            "Shape2",
            "#[derive(Clone)]\nenum Shape2 {\n    V0(Integer),\n    V1(ForeignHandle),\n}",
        ),
        ("Shape2", ""),
        (
            "Shape2",
            "mod a { type Shape2 = Binary; }\ntype Shape2 = Socket;",
        ),
        ("Box<dyn Fn()>", ""),
    ] {
        let unions = union(content, more);
        assert_eq!(
            left(&unions, code),
            format!("{unions}\n{code}"),
            "{content} {more}"
        );
    }
    // A type that holds itself is what its other parts are.
    for (tail, goes) in [("Binary", true), ("Socket", false)] {
        let unions = union("Shape2", &format!("struct Shape2(List<Shape2>, {tail});"));
        assert_eq!(left(&unions, code).contains("V0,"), goes, "{tail}");
    }
    // Every type of a cycle owns what one of them owns, in any order.
    for tail in ["Binary", "Socket"] {
        let first = format!("type Shape2 = crate::ExnShared<(List<Shape3>, {tail}, )>;");
        let second = "type Shape3 = List<Shape2>;".to_owned();
        for (one, other) in [("Shape2", "Shape3"), ("Shape3", "Shape2")] {
            for more in [[&first, &second], [&second, &first]] {
                let unions = format!(
                    "#[derive(Clone)]\nenum Shape1 {{\n    V0({one}),\n    V1({other}),\n}}\nenum Shape9 {{\n    V0({one}),\n    V1({other}),\n}}\n{}\n{}",
                    more[0], more[1]
                );
                let code = "match z { Shape9::V0(b) => { f(b); g(Shape1::V0(b.clone())) }, Shape9::V1(b) => { f(b); g(Shape1::V1(b.clone())) } }; match a { Shape1::V0(_) => 1, Shape1::V1(_) => 2 }";
                let result = left(&unions, code);
                if tail == "Socket" {
                    assert_eq!(result, format!("{unions}\n{code}"));
                } else {
                    assert!(result.contains("g(Shape1::V0)") && result.contains("g(Shape1::V1)"));
                }
            }
        }
    }
    // A clone or drop that is not derived could do anything.
    for own in ["Clone", "Drop"] {
        let unions = union(
            "Shape2",
            &format!("struct Shape2(Binary);\nimpl {own} for Shape2 {{ }}"),
        );
        is_same(&unions, code);
    }
}

#[test]
fn a_union_that_can_show_its_content_stays() {
    let code = "let a = Shape1::V0(\"x\"); match a { Shape1::V0(_) => 1 }";
    for derived in ["Clone, Debug", "Clone, PartialEq, Eq, Hash", "Debug"] {
        let union = format!("#[derive({derived})]\nenum Shape1 {{\n    V0(&'static str),\n}}");
        assert_eq!(left(&union, code), format!("{union}\n{code}"), "{derived}");
    }
    for more in [
        "type Other = Shape1;",
        "use Shape1::*;",
        "use Shape1::{V0, V1};",
        "impl Shape1 { fn f(&self) { match self { Self::V0(_) => 1 } } }",
        "mod m { impl T for Shape1 { fn f(&self) { match self { Self::V0(a) => a } } } }",
        "f(a.map(Shape1::V0));",
        "f(size_of::<Shape1>());",
    ] {
        let code = format!("{code} {more}");
        assert_eq!(
            left(&text(), &code),
            format!("{}\n{code}", text()),
            "{more}"
        );
    }
}

#[test]
fn a_value_that_is_handed_on_goes_with_its_last_reader() {
    let unions = "#[derive(Clone)]\nenum Shape1 {\n    V0(&'static str),\n}\n#[derive(Clone)]\nenum Shape2 {\n    V0(&'static str),\n    V1(Shape3),\n}\ntype Shape3 = List<Binary>;";
    let made = "let a = Shape1::V0(\"x\");";
    let read = "match b { Shape2::V0(_) => 1, _ => 2 }";
    // Both unions, since only the second reads the first.
    let code =
        format!("{made} let b = match a {{ Shape1::V0(member) => Shape2::V0(member) }}; {read}");
    let result = left(unions, &code);
    assert!(result.contains("let a = Shape1::V0; let b = match a { Shape1::V0 => Shape2::V0 };"));
    // Another use of the local keeps the first one only.
    let code = format!(
        "{made} let b = match a {{ Shape1::V0(member) => {{ f(member); Shape2::V0(member) }} }}; {read}"
    );
    let result = left(unions, &code);
    assert!(result.contains("Shape1::V0(member) => { f(member); Shape2::V0 }"));
    assert!(result.contains("Shape1::V0(\"x\")"));
    // A text names it, and so does an arm inside.
    for used in [
        "format!(\"{member}\");",
        "match c { Shape1::V0(member) => member };",
    ] {
        let code = format!(
            "{made} let b = match a {{ Shape1::V0(member) => {{ {used} Shape2::V0(member) }} }}; {read}"
        );
        assert!(
            left(unions, &code).contains("let a = Shape1::V0(\"x\")"),
            "{used}"
        );
    }
    // `_` leaves a copied value where it is, but not one that is moved.
    let code = "let b = match a { Shape4::V0(member) => Shape2::V0(member) };";
    let copied = format!(
        "{unions}\n#[derive(Clone, PartialEq)]\nenum Shape4 {{\n    V0(&'static str),\n    V1(Shape3),\n}}"
    );
    assert!(left(&copied, code).contains("Shape4::V0(_) => Shape2::V0 }"));
    let code = "let b = match a { Shape4::V1(member) => Shape2::V1(member.clone()) };";
    assert!(left(&copied, code).contains(code));
}

#[test]
fn an_imported_variant_is_no_local() {
    // Here as in a program, where the names of variants are known.
    let main = "fn main() { let a = Shape1::V0(false); let _ = match a { Shape1::V0(flag) => 1, _ => 2 }; }";
    let unions = "#[derive(Clone)]\nenum Shape1 {\n    V0(bool),\n    V1(i64),\n}\n";
    let pruned = |more: &str| {
        let mut source = format!("{unions}{more}{main}\n");
        crate::emit::prune::apply(&mut source, &mut Vec::new());
        source
    };
    let imported = "enum Other { flag }\nuse Other::*;\n";
    assert!(pruned(imported).contains("Shape1::V0(false)"));
    assert!(!pruned("").contains("Shape1::V0(false)"));
}
