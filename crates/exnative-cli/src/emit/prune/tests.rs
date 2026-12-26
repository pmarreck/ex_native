use super::*;
use crate::diagnostic::Span;

/// What is left of a program, without line breaks.
fn kept(source: &str) -> String {
    let mut rust = source.to_owned();
    apply(&mut rust, &mut Vec::new());
    rust.split('\n').collect::<Vec<_>>().join(" ").trim().into()
}

#[test]
fn keeps_what_main_reaches() {
    let source = "fn main() { a(); }\nfn a() { b::<C>(LIMIT) }\nfn b<T>(_: u8) {}\nfn unused() { also_unused() }\nfn also_unused() {}\nstruct C;\nconst LIMIT: u8 = 1;\nstatic OTHER: [u8; 2] = [1; 2];\n";
    assert_eq!(
        kept(source),
        "fn main() { a(); } fn a() { b::<C>(LIMIT) } fn b<T>(_: u8) {} struct C; const LIMIT: u8 = 1;"
    );
}

#[test]
fn a_trait_is_used_through_its_methods() {
    let source = "trait Named { fn name(&self); }\nimpl Named for u8 { fn name(&self) {} }\ntrait Idle { fn idle(&self); }\nimpl Idle for u8 { fn idle(&self) {} }\nfn main() { 1_u8.name() }";
    assert_eq!(
        kept(source),
        "trait Named { fn name(&self); } impl Named for u8 { fn name(&self) {} } fn main() { 1_u8.name() }"
    );
}

#[test]
fn an_impl_needs_every_own_type_of_its_header() {
    let source = "struct Used;\nstruct Failure;\nimpl From<Failure> for Used { fn from(_: Failure) -> Self { Used } }\nimpl Drop for Used { fn drop(&mut self) { log() } }\nfn log() {}\nfn main() { let _ = Used; }";
    assert_eq!(
        kept(source),
        "struct Used; impl Drop for Used { fn drop(&mut self) { log() } } fn log() {} fn main() { let _ = Used; }"
    );
}

#[test]
fn an_impl_brings_the_traits_of_its_bounds() {
    // Nothing else mentions the traits or their methods.
    let source = "trait End { fn end(&self); }\ntrait Other { fn other(&self); }\nstruct Used<T>(T);\nimpl<T: End, F: Fn(u8) -> T> Used<(T, F)> where T: Other { fn go() {} }\nfn main() { Used::go() }";
    assert_eq!(kept(source), source.replace('\n', " "));
    // Not for a type that nothing uses.
    let source = "trait End { fn end(&self); }\nstruct Idle<T>(T);\nimpl<T: End> Idle<T> { fn stay() {} }\nfn main() {}";
    assert_eq!(kept(source), "fn main() {}");
}

#[test]
fn an_own_type_does_not_hide_a_library_trait() {
    // The path decides that the impl stays, and that it does not mention
    // the type with the same name.
    let source = "struct Used;\nstruct Error;\nimpl std::error::Error for Used {}\nfn main() { let _ = Used; }";
    assert_eq!(
        kept(source),
        "struct Used; impl std::error::Error for Used {} fn main() { let _ = Used; }"
    );
}

#[test]
fn own_functions_need_a_mention_and_their_type() {
    let source = "struct Used(u8);\nimpl Used {\n    const ONE: u8 = 1;\n    fn new() -> Self { Self(Self::ONE) }\n    /// Not called.\n    fn idle(&self) { only_idle() }\n    fn late(&self) {}\n}\nfn only_idle() {}\nstruct Idle;\nimpl Idle { fn new() -> Self { Idle } }\nstruct Late;\nimpl Late { fn go(&self) {} }\nimpl Iterator for Used { type Item = u8; fn next(&mut self) -> Option<u8> { None } }\nfn main() { x.go(); let y = Used::new(); y.late(); let _ = Late; }";
    assert_eq!(
        kept(source),
        "struct Used(u8); impl Used {     const ONE: u8 = 1;     fn new() -> Self { Self(Self::ONE) }     fn late(&self) {} } struct Late; impl Late { fn go(&self) {} } impl Iterator for Used { type Item = u8; fn next(&mut self) -> Option<u8> { None } } fn main() { x.go(); let y = Used::new(); y.late(); let _ = Late; }"
    );
}

#[test]
fn an_impl_for_an_alias_stays() {
    // Values can have the aliased type without mentioning the alias.
    let source = "type Pair = (u8, u8);\ntrait Order { fn order(&self); }\nimpl Order for Pair { fn order(&self) {} }\nfn main() { (1, 2).order() }";
    assert_eq!(kept(source), source.replace('\n', " "));
}

#[test]
fn modules_are_searched_and_test_modules_dropped() {
    let source = "mod runtime {\nuse super::*;\npub(crate) async fn go() {}\npub fn idle() {}\n#[cfg(test)]\nmod tests {\n#[test]\nfn idle() {}\n}\n}\nfn main() { runtime::go(); }";
    assert_eq!(
        kept(source),
        "mod runtime { use super::*; pub(crate) async fn go() {} } fn main() { runtime::go(); }"
    );
}

#[test]
fn literals_and_comments_hide_nothing() {
    let source = r###"fn main() { let _ = ('{', '\'', '"', b'}', "} fn x() {", r#"" } "#, 'a'..='z'); 'exit: loop { break 'exit } } /* } /* { */ */ // }
fn unused(_: &'static str) -> [u8; 2] { [b'{'; 2] }
macro_rules! unused_macro { () => { fn hidden() {} } }
const SHOWN: u8 = 1;
fn shown() { println!("{SHOWN} {{HIDDEN}} {}", 1) }
const HIDDEN: u8 = 1;
tokio::task_local! { static PATH: u8 = shown(); }"###;
    let left = kept(source);
    assert!(!left.contains("fn unused") && !left.contains("unused_macro"));
    assert!(left.contains("const SHOWN") && left.contains("break 'exit } }"));
}

#[test]
fn exported_functions_and_inner_attributes_stay() {
    let source = "#![recursion_limit = \"256\"]\n#[unsafe(no_mangle)]\npub extern \"C\" fn entry() {}\nunsafe extern \"C\" { fn outside(); }\n#[inline(never)]\nunsafe fn idle() {}\nfn main() { unsafe { outside() } }";
    let left = kept(source);
    assert!(left.contains("fn entry") && left.contains("recursion_limit"));
    assert!(left.contains("fn outside") && !left.contains("idle") && !left.contains("inline"));
}

#[test]
fn a_comment_goes_with_its_item_and_a_notice_stays() {
    let source = "// SPDX-License-Identifier: Apache-2.0\n\n/// About the function,\n/// in two lines.\nfn unused() {}\n\nfn main() {} // the start\n// About the constant.\nconst UNUSED: u8 = 1;\n";
    assert_eq!(
        kept(source),
        "// SPDX-License-Identifier: Apache-2.0  fn main() {} // the start"
    );
}

#[test]
fn the_source_map_follows_its_lines() {
    let source =
        "fn unused() {\n}\n\nfn main() {\n    used();\n}\nfn idle() {}\nfn used() {\n    1;\n}\n";
    let span = Span {
        file: String::new(),
        line: 1,
        column: 1,
        end_line: None,
        end_column: None,
    };
    let mut mappings: Vec<_> = (1..=10)
        .map(|generated_line| Mapping {
            generated_line,
            node: "",
            source: &span,
        })
        .collect();
    let mut rust = source.to_owned();
    apply(&mut rust, &mut mappings);
    let old: Vec<_> = source.lines().collect();
    let new: Vec<_> = rust.lines().collect();
    let lines: Vec<_> = mappings
        .iter()
        .map(|mapping| new[mapping.generated_line - 1])
        .collect();
    assert_eq!(lines, [old[3], old[4], old[5], old[7], old[8], old[9]]);
    assert_eq!(lines, new);
}

#[test]
fn a_type_path_or_a_method_call_reaches_no_free_function() {
    let source = "struct Number;\nimpl Number { fn normalize() {} fn scale(&self) {} }\nmod text {\n    pub fn normalize() { only_text() }\n    fn only_text() {}\n    pub fn scale() {}\n}\nfn main() { Number::normalize(); Number.scale() }";
    assert_eq!(
        kept(source),
        "struct Number; impl Number { fn normalize() {} fn scale(&self) {} } mod text { } fn main() { Number::normalize(); Number.scale() }"
    );
}

#[test]
fn a_type_path_reaches_only_the_functions_of_that_type() {
    let source = "struct Used;\nimpl Used { fn new() {} }\nstruct Other;\nimpl Other { fn new() {} }\nfn main() { Used::new(); let _ = Other; }";
    assert_eq!(
        kept(source),
        "struct Used; impl Used { fn new() {} } struct Other; impl Other {  } fn main() { Used::new(); let _ = Other; }"
    );
}

#[test]
fn a_plain_name_reaches_no_own_function_and_a_range_is_no_method_call() {
    let source = "struct Used;\nimpl Used { fn limit() {} }\nfn limit() -> u8 { 1 }\nfn end() -> u8 { 2 }\nfn main() { let _ = Used; for _ in limit()..end() {} }";
    assert_eq!(
        kept(source),
        "struct Used; impl Used {  } fn limit() -> u8 { 1 } fn end() -> u8 { 2 } fn main() { let _ = Used; for _ in limit()..end() {} }"
    );
}

#[test]
fn a_field_read_reaches_no_own_function() {
    let source = "struct Clock { time: u8 }\nimpl Clock {\nfn time(&self) -> u8 { self.time }\n}\nfn main() { let clock = Clock { time: 1 }; clock.time; clock.time.max(2); }";
    assert_eq!(
        kept(source),
        "struct Clock { time: u8 } impl Clock { } fn main() { let clock = Clock { time: 1 }; clock.time; clock.time.max(2); }"
    );
}

#[test]
fn a_call_with_types_or_with_the_arguments_of_a_macro_reaches_its_function() {
    for call in ["Kind.go::<u8>()", "Kind.go ()", "call!(Kind, ())"] {
        let source = format!(
            "macro_rules! call {{ ($value:expr, $arguments:tt) => {{ $value.{} $arguments }} }}\nstruct Kind;\nimpl Kind {{ fn go<T>(&self) {{}} }}\nfn main() {{ {call} }}",
            if call.starts_with("call") {
                "go"
            } else {
                "other"
            }
        );
        assert!(kept(&source).contains("fn go"), "{call}");
    }
}

#[test]
fn a_call_on_self_reaches_the_function_of_that_type() {
    let source = "struct Used;\nimpl Used {\nfn size(&self) { self.bits() }\nfn bits(&self) {}\n}\nstruct Other;\nimpl Other { fn bits(&self) {} }\nfn main() { Used.size(); let _ = Other; }";
    assert_eq!(
        kept(source),
        "struct Used; impl Used { fn size(&self) { self.bits() } fn bits(&self) {} } struct Other; impl Other {  } fn main() { Used.size(); let _ = Other; }"
    );
}

#[test]
fn a_call_on_self_can_reach_another_type_or_a_trait() {
    // `Outer` has no `bits` of its own and derefs to `Inner`, and the
    // field of `self` has a type of its own.
    let source = "struct Inner;\nimpl Inner { fn bits(&self) {} }\nstruct Outer(Inner);\nimpl std::ops::Deref for Outer { type Target = Inner; fn deref(&self) -> &Inner { &self.0 } }\nimpl Outer { fn size(&self) { self.bits() } }\nfn main() { Outer(Inner).size() }";
    assert!(kept(source).contains("fn bits"));
    let source = "struct Inner;\nimpl Inner { fn bits(&self) {} }\nstruct Outer(Inner);\nimpl Outer { fn bits(&self) { self.0.bits() } }\nfn main() { Outer(Inner).bits() }";
    assert_eq!(kept(source).matches("fn bits").count(), 2);
    let source = "trait Sized2 { fn bits(&self) {} fn size(&self) { self.bits() } }\nstruct Used;\nimpl Sized2 for Used { fn bits(&self) {} }\nfn main() { Used.size() }";
    assert_eq!(kept(source).matches("fn bits").count(), 2);
}

#[test]
fn a_path_that_may_name_several_things_keeps_them_all() {
    // An alias, `Self`, a type parameter and a module can each lead there.
    let source = "struct Used;\ntype Alias = Used;\nimpl Used { fn one() { Self::two() } fn two() {} fn five() {} }\ntrait Third { fn three(); }\nimpl Third for Used { fn three() {} }\nmod inner { pub fn four() {} }\nfn main() { Alias::one(); inner::four(); go::<Used>(); <Used>::five() }\nfn go<T: Third>() { T::three() }";
    assert_eq!(kept(source), source.replace('\n', " "));
}

#[test]
fn a_renamed_library_type_has_no_function_of_the_program() {
    let source = "use std::{rc::Rc as Shared, cell::OnceCell as Once};\nstruct Used;\nimpl Used {\n    fn new() {}\n    fn go(&self) {}\n}\nfn main() { crate::Shared::new(1); Once::new(); Used.go() }";
    assert_eq!(
        kept(source),
        "use std::{rc::Rc as Shared, cell::OnceCell as Once}; struct Used; impl Used {     fn go(&self) {} } fn main() { crate::Shared::new(1); Once::new(); Used.go() }"
    );
}

#[test]
fn an_alias_of_a_struct_leads_to_its_functions_alone() {
    let source = "struct Used;\nimpl Used { fn new() {} }\nstruct Idle;\nimpl Idle {\n    fn new() {}\n    fn go(&self) {}\n}\ntype Alias = crate::Used;\nfn main() { Alias::new(); Idle.go() }";
    assert_eq!(
        kept(source),
        "struct Used; impl Used { fn new() {} } struct Idle; impl Idle {     fn go(&self) {} } type Alias = crate::Used; fn main() { Alias::new(); Idle.go() }"
    );
}

#[test]
fn an_import_leaves_the_type_its_name() {
    let source = "mod inner {\npub struct Used;\nimpl Used { pub fn new() {} }\n}\nuse inner::Used;\nstruct Idle;\nimpl Idle {\n    fn new() {}\n    fn go(&self) {}\n}\nfn main() { Used::new(); Idle.go() }";
    assert_eq!(
        kept(source),
        "mod inner { pub struct Used; impl Used { pub fn new() {} } } use inner::Used; struct Idle; impl Idle {     fn go(&self) {} } fn main() { Used::new(); Idle.go() }"
    );
}

#[test]
fn an_alias_with_two_meanings_keeps_both() {
    let source = "struct One;\nimpl One { fn new() {} }\nstruct Two;\nimpl Two { fn new() {} }\nmod inner {\npub type Alias = super::One;\n}\ntype Alias = Two;\nfn main() { Alias::new(); inner::Alias::new(); let _ = (One, Two); }";
    assert_eq!(kept(source), source.replace('\n', " "));
}

#[test]
fn a_renamed_type_of_the_program_keeps_its_functions() {
    let source = "mod inner {\npub struct Used;\nimpl Used { pub fn new() {} }\n}\npub use inner::Used as Shared;\npub use self::inner::{Used as Other};\nfn main() { Shared::new() }";
    assert_eq!(kept(source), source.replace('\n', " "));
}

#[test]
fn a_type_path_reaches_the_functions_of_its_alias_and_its_traits() {
    let source = "struct Used;\ntype Alias = Used;\nimpl Alias { fn one() {} }\ntrait Named { fn name(); }\nimpl Named for Used { fn name() {} }\nfn main() { Used::one(); Used::name() }";
    assert_eq!(kept(source), source.replace('\n', " "));
}

#[test]
fn an_import_from_an_own_module_needs_a_mention() {
    let source = "mod runtime {\n    pub fn one() {}\n    pub fn two() {}\n}\nuse runtime::one;\nuse runtime::two as other;\nfn main() { one() }";
    assert_eq!(
        kept(source),
        "mod runtime {     pub fn one() {} } use runtime::one; fn main() { one() }"
    );
}

#[test]
fn a_library_type_or_function_needs_a_mention_too() {
    // Only a trait can be used without its name, and none of these is one.
    let source = "mod runtime {\n    use std::collections::BTreeMap;\n    use std::ops::Range;\n    use std::time::Duration as Span;\n    use tokio::time::timeout_at;\n    use std::mem;\n    use std::fmt::Write as _;\n    pub fn one(_: Range<u8>) { mem::take(1) }\n    fn two() -> BTreeMap<Span, u8> { timeout_at(1) }\n}\nfn main() { runtime::one(1..2) }";
    assert_eq!(
        kept(source),
        "mod runtime {     use std::ops::Range;     use std::mem;     use std::fmt::Write as _;     pub fn one(_: Range<u8>) { mem::take(1) } } fn main() { runtime::one(1..2) }"
    );
}

#[test]
fn an_import_from_the_module_above_needs_a_mention_unless_it_may_be_a_trait() {
    let source = "use std::hash::Hasher;\nstruct Used;\nstruct Other;\ntrait Named { fn name(&self); }\nmod runtime {\n    use crate::Used;\n    use super::Other;\n    use crate::Named;\n    use super::Hasher;\n    pub fn one(_: Used) {}\n}\nfn main() { runtime::one(Used) }";
    assert_eq!(
        kept(source),
        "use std::hash::Hasher; struct Used; trait Named { fn name(&self); } mod runtime {     use crate::Used;     use crate::Named;     use super::Hasher;     pub fn one(_: Used) {} } fn main() { runtime::one(Used) }"
    );
}

#[test]
fn an_import_that_code_can_use_without_its_name_stays() {
    // A trait gives its methods, a library path is unknown here, and other
    // modules can read a public import or one of several names.
    let source = "mod runtime {\n    pub trait Named { fn name(&self); }\n    pub fn one() {}\n    pub fn two() {}\n    pub fn three() {}\n}\nuse runtime::Named;\nuse std::hash::Hash;\npub use runtime::one;\nuse runtime::{two, three};\nfn main() {}";
    assert_eq!(
        kept(source),
        source.replace("\n    ", "     ").replace('\n', " ")
    );
}

#[test]
fn a_library_path_reaches_no_function_of_the_program() {
    let source = "struct Used;\nimpl Used { fn new() {} fn spawn(&self) {} fn take() {} }\nfn new() {}\nfn main() { let _ = Used; Vec::new(); tokio::spawn(1); std::mem::take(2) }";
    assert_eq!(
        kept(source),
        "struct Used; impl Used {    } fn main() { let _ = Used; Vec::new(); tokio::spawn(1); std::mem::take(2) }"
    );
}

#[test]
fn a_renamed_import_and_a_macro_argument_can_be_any_type() {
    let source = "mod inner {\n    pub struct Used;\n    impl Used { pub fn one() {} pub fn two() {} }\n}\nuse inner::{Used as Other};\nmacro_rules! call { ($kind:ident) => { $kind::two() } }\nfn main() { Other::one(); call!(Other) }";
    assert_eq!(
        kept(source),
        source.replace("\n    ", "     ").replace('\n', " ")
    );
}

#[test]
fn self_means_the_type_of_the_impl() {
    let source = "struct Used;\nimpl Used { fn make() { Self::new() } fn new() {} }\nstruct Other;\nimpl Other { fn new() {} }\ntrait Made { fn made(); }\nimpl Made for Other { fn made() { Self::own() } }\nimpl Other { fn own() {} }\nfn main() { Used::make(); Other::made() }";
    assert_eq!(
        kept(source),
        "struct Used; impl Used { fn make() { Self::new() } fn new() {} } struct Other; impl Other {  } trait Made { fn made(); } impl Made for Other { fn made() { Self::own() } } impl Other { fn own() {} } fn main() { Used::make(); Other::made() }"
    );
}

#[test]
fn a_variant_a_field_and_a_parameter_are_no_mentions() {
    let source = "enum Kind { #[default] List, Pair(Item), Named { size: u8 }, Last = 3 }\nstruct Item { key: u8 }\nstruct List;\nstruct Pair;\nstruct Named;\nstruct Last;\nfn size() {}\nfn key() {}\nfn text() {}\nfn main() { show(Kind::List) }\nfn show(text: Kind) {}";
    assert_eq!(
        kept(source),
        "enum Kind { #[default] List, Pair(Item), Named { size: u8 }, Last = 3 } struct Item { key: u8 } fn main() { show(Kind::List) } fn show(text: Kind) {}"
    );
}

#[test]
fn the_values_next_to_such_names_are_mentions() {
    let source = "enum Kind<T: Bound> { One(Item<T>), Two = LIMIT }\ntrait Bound {}\nstruct Item<T> { key: Box<Other>, more: [u8; SIZE], rest: T }\nstruct Other;\nconst LIMIT: isize = 1;\nconst SIZE: usize = 2;\nfn key() {}\nfn more() {}\nfn main() { let _: Kind<u8>; let more = 1; take(Item { key: key(), more }) }\nfn take<T>(_: T) {}";
    assert_eq!(kept(source), source.replace('\n', " "));
}

#[test]
fn thread_local_variables_stay_only_while_something_uses_them() {
    let block =
        "thread_local! { static FIRST: Stock = const { Stock(SIZE) }; static SECOND: u8 = 1; }";
    let rest = "struct Stock(u8);\nconst SIZE: u8 = 4;";
    let unused = kept(&format!("{block}\n{rest}\nfn main() {{}}"));
    assert_eq!(unused, "fn main() {}");
    for name in ["FIRST", "SECOND"] {
        let source = format!("{block}\n{rest}\nfn main() {{ {name}.with(|_| ()) }}");
        assert_eq!(kept(&source), source.replace('\n', " "));
    }
    // Other macros can do anything with their contents.
    let source = "lazy! { static FIRST: u8 = 1; }\nfn main() {}";
    assert_eq!(kept(source), source.replace('\n', " "));
}

#[test]
fn foreign_functions_stay_only_if_something_calls_them() {
    let source = "#[link(name = \"library\")]\nunsafe extern \"C\" {\n    fn used(value: u8) -> u8;\n    // Not called.\n    fn unused(value: *const u8);\n    static LEVEL: u8;\n}\nfn main() { unsafe { used(LEVEL) } }";
    let left = kept(source);
    assert!(left.contains("fn used(value: u8) -> u8;") && left.contains("static LEVEL"));
    assert!(left.contains("#[link(name = \"library\")] unsafe extern \"C\" {"));
    assert!(!left.contains("unused") && !left.contains("Not called"));
}
