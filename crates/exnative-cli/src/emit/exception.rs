//! Reports of exception structs passed to erlang:error/1 (see
//! analysis/exception.rs), their rescue bindings, and the atom keys
//! KeyError.blame/2 suggests from.

use super::{Representation, case};
use crate::analysis::{
    BuiltinMessage, ChardataMode, FunctionId, MatchException, RaisedMessage, Type,
};
use crate::shapes::Repr;
use crate::shapes::Shape;
use std::fmt::Write;

/// A `RuntimeError::KeyStruct` built from the KeyError struct in
/// `_exception`.
pub(super) fn key_struct(ty: Type, error_info: bool, representation: Representation<'_>) -> String {
    let Some(Shape::Struct { fields, .. }) = representation.shapes.get(ty) else {
        unreachable!("the analysis raises KeyError structs");
    };
    let field = |name: &str| {
        let index = fields
            .iter()
            .position(|(field, _)| field == name)
            .expect("KeyError declares key, term, and message");
        (format!("&(_exception).{index}"), fields[index].1)
    };
    let (key, key_ty) = field("key");
    let (term, term_ty) = field("term");
    let (message, message_ty) = field("message");
    format!(
        "RuntimeError::KeyStruct(Box::new(KeyStructError {{ message: {}, key: {}, key_atom: {}, term_atom: {}, term: {}, keys: {}, error_info: {error_info}, value: Box::new(_exception) }}))",
        binary_of(&message, message_ty, representation),
        case::value_text(&key, key_ty, representation),
        atom_of(&key, key_ty, representation),
        atom_of(&term, term_ty, representation),
        case::term_text(&term, term_ty, representation),
        atom_keys(&term, term_ty, representation),
    )
}

/// A `RuntimeError::Exception` for the exception struct in `_exception`,
/// whose report uses the built-in formatter or the source message/1.
pub(super) fn raised(
    module: &str,
    message: &RaisedMessage,
    ty: Type,
    error_info: bool,
    indices: &std::collections::BTreeMap<&FunctionId, usize>,
    representation: Representation<'_>,
) -> String {
    let message = match message {
        #[cfg(feature = "independent")]
        RaisedMessage::Predicate {
            message,
            code,
            argument,
        } => {
            let bytes = builtin_message(
                BuiltinMessage::Assertion(*message),
                "_raised",
                representation,
            );
            let line = format!("code: assert {code}\n");
            let mut render =
                format!("let mut _bytes = {bytes}; _bytes.extend_from_slice({line:?}.as_bytes());");
            if let Some((args, ty)) = argument {
                let text = case::value_text("_item", *ty, representation);
                write!(render, r#"
                    _bytes.extend_from_slice(b"arguments:\n");
                    for (_i, _item) in _raised.{args}.iter().enumerate() {{
                        _bytes.extend_from_slice(format!("\n         # {{}}\n         {{}}\n", _i + 1, {text}).as_bytes());
                    }}
                    _bytes.push(b'\n');"#).unwrap();
            }
            format!(
                "{{ let _raised = _exception.clone(); Box::new(move || {{ {render} Ok(_bytes) }}) }}"
            )
        }
        #[cfg(feature = "independent")]
        RaisedMessage::Comparison {
            message,
            code,
            left,
            right,
        } => {
            let bytes = builtin_message(
                BuiltinMessage::Assertion(*message),
                "_raised",
                representation,
            );
            let text = |(i, ty)| case::value_text(&format!("&_raised.{i}"), ty, representation);
            let line = format!("code:  assert {code}\n");
            let (a, b) = (text(*left), text(*right));
            format!(
                r#"{{ let _raised = _exception.clone(); Box::new(move || {{
                let mut _bytes = {bytes};
                _bytes.extend_from_slice({line:?}.as_bytes());
                _bytes.extend_from_slice(format!("left:  {{}}\nright: {{}}\n", {a}, {b}).as_bytes());
                Ok(_bytes)
            }}) }}"#
            )
        }
        #[cfg(feature = "independent")]
        RaisedMessage::Mailbox {
            assertion,
            message,
            context,
            item,
            pattern,
        } => {
            let bytes = builtin_message(
                BuiltinMessage::Assertion(*message),
                "_raised",
                representation,
            );
            let code = format!("code: {assertion} {pattern}\n");
            let mut render =
                format!("let mut _bytes = {bytes}; _bytes.extend_from_slice({code:?}.as_bytes());");
            if let Some(ty) = item {
                let text = case::value_text("_item", *ty, representation);
                let prefix = format!("       pattern: {pattern}\n       value:   ");
                write!(
                    render,
                    r#"
                    for (_i, _item) in _raised.{context}.2.iter().enumerate() {{
                        if _i == 0 {{ _bytes.extend_from_slice(b"mailbox:\n"); }}
                        else {{ _bytes.push(b'\n'); }}
                        _bytes.extend_from_slice({prefix:?}.as_bytes());
                        _bytes.extend_from_slice({text}.as_bytes());
                        _bytes.push(b'\n');
                    }}"#
                )
                .unwrap();
            }
            format!(
                "{{ let _raised = _exception.clone(); Box::new(move || {{ {render} Ok(_bytes) }}) }}"
            )
        }
        RaisedMessage::Builtin(message) => {
            let bytes = builtin_message(*message, "_raised", representation);
            format!("{{ let _raised = _exception.clone(); Box::new(move || Ok({bytes})) }}")
        }
        RaisedMessage::Callback(message, message_type) => {
            let message_type = *message_type;
            // A message/1 result that is not a binary is described as
            // Exception.message/1 describes it, with the exception named `value`.
            let bytes = |value: &str| {
                if message_type.is_binary() {
                    return if representation.owned_binary {
                        "_message.as_bytes().to_vec()".to_owned()
                    } else {
                        "_message.to_vec()".to_owned()
                    };
                }
                let binary = binary_of("&_message", message_type, representation);
                let result = case::value_text("&_message", message_type, representation);
                let exception = case::value_text(&format!("&{value}"), ty, representation);
                format!(
                    "match {binary} {{ Some(_bytes) => _bytes, None => format!(\"got {{}} while retrieving Exception.message/1 for {{}} (expected a string)\", {result}, {exception}).into_bytes() }}"
                )
            };
            let index = indices[&message];
            // A pure actor callback's failure is part of the eventual report,
            // not the error observed by a rescue of the original exception.
            if representation.actor_context {
                let bytes = bytes("_exception");
                format!(
                    "{{ let _message = exn_{index}(_exception.clone(), _actor).map(|_message| {bytes}).map_err(ExceptionMessageFailure::from); Box::new(move || _message.clone()) }}"
                )
            } else {
                let bytes = bytes("_raised");
                format!(
                    "{{ let _raised = _exception.clone(); Box::new(move || exn_{index}(_raised.clone()).map(|_message| {bytes}).map_err(ExceptionMessageFailure::from)) }}"
                )
            }
        }
    };
    let inspected = case::value_text("&_exception", ty, representation);
    format!(
        "{{ let _value = _exception.clone(); RuntimeError::Exception(Box::new(RaisedException {{ module: {module:?}, message: {message}, inspected: Box::new(move || {inspected}), error_info: {error_info}, value: Box::new(_value) }})) }}"
    )
}

/// Forward an atom error with its original report when erlang.raise/3
/// keeps both the reason and the caught stack. The caller has already
/// evaluated the new reason, which can have effects or itself raise.
pub(super) fn forward_atom_error(rust: &mut String, ty: Type, representation: Representation<'_>) {
    if ty.is_atom() {
        rust.push_str(
            "; if _try_error.raw_atom_reason() == Some(_reason) { return Err(_try_error); }",
        );
    } else if let Some(Shape::Union(members)) = representation.shapes.get(ty)
        && members.iter().any(|member| member.is_atom())
    {
        let atom = atom_of("&_reason", ty, representation);
        write!(
            rust,
            "; if matches!({atom}, Some(_atom) if _try_error.raw_atom_reason() == Some(_atom)) \
             {{ return Err(_try_error); }}"
        )
        .unwrap();
    }
}

/// `Option<&'static str>`: the value's name when it is an atom.
fn atom_of(value: &str, ty: Type, representation: Representation<'_>) -> String {
    match representation.shapes.layout(ty) {
        (Repr::Atom, _) => format!("Some(*({value}))"),
        (Repr::Shape(id), Some(Shape::Union(members))) => {
            union_match(value, id, members, |member, ty| {
                atom_of(member, ty, representation)
            })
        }
        _ => "None".into(),
    }
}

/// `Option<Vec<u8>>`: the value's bytes when it is a binary.
pub(super) fn binary_of(value: &str, ty: Type, representation: Representation<'_>) -> String {
    match representation.shapes.layout(ty) {
        (Repr::Binary, _) if representation.owned_binary => {
            format!("Some(({value}).as_bytes().to_vec())")
        }
        (Repr::Binary, _) => format!("Some(({value}).to_vec())"),
        (Repr::Shape(id), Some(Shape::Union(members))) => {
            union_match(value, id, members, |member, ty| {
                binary_of(member, ty, representation)
            })
        }
        _ => "None".into(),
    }
}

/// `Option<Box<[&'static str]>>`: the keys KeyError.blame/2 suggests from,
/// when the value is a map whose keys are all atoms, in the map's iteration
/// order, or a keyword list, in list order. Map order is unspecified, as on
/// BEAM, so it only decides ties in similarity at the fifth suggestion.
pub(super) fn atom_keys(value: &str, ty: Type, representation: Representation<'_>) -> String {
    match representation.shapes.get(ty) {
        Some(Shape::Union(members)) => {
            let Repr::Shape(id) = representation.shapes.repr(ty) else {
                unreachable!("unions are shapes")
            };
            union_match(value, id, members, |member, ty| {
                atom_keys(member, ty, representation)
            })
        }
        Some(Shape::Map(Some((key, _)), _)) => {
            let atom = atom_of("_key", *key, representation);
            if atom == "None" {
                return "None".into();
            }
            format!(
                "{{ let mut _keys = Vec::new(); let mut _atoms = true; for (_key, _) in ({value}).iter() {{ match {atom} {{ Some(_name) => _keys.push(_name), None => {{ _atoms = false; break; }} }} }} _atoms.then(|| _keys.into_boxed_slice()) }}"
            )
        }
        Some(Shape::List(Some(element)) | Shape::ListPrefix { element, .. }) => {
            let pair = keyword_atom("_item", *element, representation);
            if pair == "None" {
                return "None".into();
            }
            format!(
                "{{ let mut _keys = Vec::new(); let mut _keyword = true; for _item in ({value}).iter() {{ match {pair} {{ Some(_name) => _keys.push(_name), None => {{ _keyword = false; break; }} }} }} _keyword.then(|| _keys.into_boxed_slice()) }}"
            )
        }
        _ => "None".into(),
    }
}

/// `Option<&'static str>`: the key of a keyword list item, a two-element
/// tuple whose first element is an atom.
fn keyword_atom(value: &str, ty: Type, representation: Representation<'_>) -> String {
    match representation.shapes.get(ty) {
        Some(Shape::Tuple(fields)) if fields.len() == 2 => {
            atom_of(&format!("&({value}).0"), fields[0], representation)
        }
        Some(Shape::Union(members)) => {
            let Repr::Shape(id) = representation.shapes.repr(ty) else {
                unreachable!("unions are shapes")
            };
            union_match(value, id, members, |member, ty| {
                keyword_atom(member, ty, representation)
            })
        }
        _ => "None".into(),
    }
}

fn union_match(
    value: &str,
    id: usize,
    members: &[Type],
    arm: impl Fn(&str, Type) -> String,
) -> String {
    let mut text = format!("match {value} {{ ");
    for (index, &member) in members.iter().enumerate() {
        write!(
            text,
            "Shape{id}::V{index}(_member) => {}, ",
            arm("_member", member)
        )
        .unwrap();
    }
    text.push('}');
    text
}

/// The rescue binding of a raised exception struct: the value the error
/// carries, taken back as one of the layouts the protected body raises.
pub(super) fn rescued(ty: Type, representation: Representation<'_>) -> String {
    let raised = "match _try_error.source_error() { RuntimeError::Exception(_raised) => _raised.value.as_ref(), RuntimeError::KeyStruct(_raised) => _raised.value.as_ref(), _ => unreachable!(\"a raised exception struct\") }";
    let take = |ty: Type| format!("_raised.downcast_ref::<{}>()", representation.rust_type(ty));
    match representation.shapes.layout(ty) {
        (Repr::Shape(id), Some(Shape::Union(members))) => {
            let mut text = format!("{{ let _raised: &dyn std::any::Any = {raised}; ");
            for (index, &member) in members.iter().enumerate() {
                write!(
                    text,
                    "if let Some(_value) = {} {{ Shape{id}::V{index}(_value.clone()) }} else ",
                    take(member)
                )
                .unwrap();
            }
            text.push_str("{ unreachable!(\"a raised layout\") } }");
            text
        }
        _ => format!(
            "{{ let _raised: &dyn std::any::Any = {raised}; {}.expect(\"the raised layout\").clone() }}",
            take(ty)
        ),
    }
}

pub(super) fn arity_field(ty: Type, rep: Representation<'_>) -> Type {
    let Some(Shape::Struct { fields, .. }) = rep.shapes.get(ty) else {
        unreachable!("exception struct")
    };
    fields
        .iter()
        .find(|(name, _)| name == "arity")
        .expect("exception arity")
        .1
}

pub(super) fn rescue_arity(ty: Type, rep: Representation<'_>) -> String {
    let ty = arity_field(ty, rep);
    let number = if rep.bigint { "Integer::Small(n)" } else { "n" };
    let Some(&nil) = rep.shapes.alternatives(&ty).iter().find(|&&t| t.is_atom()) else {
        return format!("{{ let n = _arity.expect(\"known error arity\"); {number} }}");
    };
    let present = rep.shapes.convert(number, Type::Integer, ty);
    let absent = rep.shapes.convert("\"nil\"", nil, ty);
    format!("match _arity {{ Some(n) => {present}, None => {absent} }}")
}

pub(super) fn arity_text(value: &str, ty: Type, rep: Representation<'_>) -> String {
    let shapes = rep.shapes;
    if ty.is_atom() || ty.is_integer() {
        return format!("{value}.to_string()");
    }
    let mut arms = String::new();
    for &member in shapes.alternatives(&ty) {
        let pattern = shapes
            .pattern_for("n", ty, member)
            .expect("arity alternative");
        write!(arms, "{pattern} => n.to_string(), ").unwrap();
    }
    format!("(match &{value} {{ {arms} }})")
}

pub(super) fn rescued_function_clause(
    ty: Type,
    native: Type,
    includes_raised: bool,
    representation: Representation<'_>,
) -> String {
    let arity = rescue_arity(native, representation);
    let normalized = format!(
        "crate::ExnShared::new((\"true\", \"nil\", {arity}, \"nil\", _name, \"nil\", _module))"
    );
    let value = representation.shapes.convert(&normalized, native, ty);
    let fallback = if representation.traced_atom {
        r#".or_else(|| _try_error.traced_identity("function_clause"))"#
    } else {
        ""
    };
    let native = format!(
        "{{ let Some((_module,_name,_arity)) = _try_error.function_clause_info().map(|info| (info.module,info.name,Some(info.arity))){fallback} else {{ return Err(_try_error); }}; {value} }}"
    );
    if includes_raised {
        let raised = rescued(ty, representation);
        format!(
            "if matches!(_try_error.source_error(), RuntimeError::Exception(_)) {{ {raised} }} else {{ {native} }}"
        )
    } else {
        native
    }
}

pub(super) fn rescued_unicode_conversion(
    ty: Type,
    binary: Option<Type>,
    charlist: Option<Type>,
    includes_raised: bool,
    representation: Representation<'_>,
) -> String {
    let mut text = String::from("match _try_error.source_error() { ");
    if includes_raised {
        let value = rescued(ty, representation);
        write!(text, "RuntimeError::Exception(_) => {value}, ").unwrap();
    }
    for (layout, mode) in [
        (binary, ChardataMode::Binary),
        (charlist, ChardataMode::Charlist),
    ] {
        if let Some(layout) = layout {
            let (pattern, value) = unicode_conversion_payload(mode, layout, ty, representation);
            write!(text, "{pattern} => {value}, ").unwrap();
        }
    }
    text.push_str("_ => return Err(_try_error), }");
    text
}

pub(super) fn unicode_conversion_payload(
    mode: ChardataMode,
    source: Type,
    target: Type,
    representation: Representation<'_>,
) -> (String, String) {
    let (kind, prefix) = match mode {
        ChardataMode::Binary => ("Binary", "Binary::from_buffer(_prefix.clone())"),
        ChardataMode::Charlist if representation.bigint => (
            "Charlist",
            "utf8_charlist(std::str::from_utf8(_prefix).expect(\"validated Unicode prefix\"), |c| Integer::Small(i64::from(u32::from(c))))",
        ),
        ChardataMode::Charlist => (
            "Charlist",
            "utf8_charlist(std::str::from_utf8(_prefix).expect(\"validated Unicode prefix\"), |c| i64::from(u32::from(c)))",
        ),
        ChardataMode::Io => unreachable!("IO reports an argument error"),
    };
    let pattern = format!(
        "RuntimeError::UnicodeConversion {{ prefix: UnicodePrefix::{kind}(_prefix), message: _message }}"
    );
    let value = format!(
        "crate::ExnShared::new((\"true\", {prefix}, Binary::from_buffer(_message.as_bytes().to_vec())))"
    );
    (
        pattern,
        representation.shapes.convert(&value, source, target),
    )
}

pub(super) fn builtin_message(
    message: BuiltinMessage,
    value: &str,
    representation: Representation<'_>,
) -> String {
    let text = |index, ty| case::value_text(&format!("&{value}.{index}"), ty, representation);
    let term = |index, ty| case::term_text(&format!("&{value}.{index}"), ty, representation);
    match message {
        #[cfg(feature = "independent")]
        BuiltinMessage::CaughtAssertion => r#"{
            let RuntimeError::Exception(_raised) = _try_error.source_error() else {
                unreachable!("an assertion is a raised exception struct")
            };
            let Ok(_bytes) = (_raised.message)() else {
                unreachable!("the built-in assertion formatter cannot raise")
            };
            _bytes
        }"#
        .to_owned(),
        BuiltinMessage::Assertion(index) => {
            let bytes = if representation.owned_binary {
                ".as_bytes()"
            } else {
                ""
            };
            format!(
                r#"{{
                let mut _bytes = b"\n\n".to_vec();
                for &_byte in {value}.{index}{bytes} {{
                    _bytes.push(_byte);
                    if _byte == b'\n' {{ _bytes.extend_from_slice(b"     "); }}
                }}
                _bytes.push(b'\n');
                _bytes
            }}"#
            )
        }
        BuiltinMessage::BinaryField(index) => {
            let bytes = if representation.owned_binary {
                ".as_bytes()"
            } else {
                ""
            };
            format!("{value}.{index}{bytes}.to_vec()")
        }
        BuiltinMessage::Protocol {
            protocol,
            description,
            value: (index, ty),
            kind,
        } => {
            let detail = if representation.owned_binary {
                ".as_bytes()"
            } else {
                ""
            };
            let inspected = term(index, ty);
            format!(
                r#"{{ let mut _bytes = format!("protocol {{}} not implemented for {kind}", inspect_atom({value}.{protocol})).into_bytes();
                let _detail = {value}.{description}{detail};
                if !_detail.is_empty() {{ _bytes.extend_from_slice(b", "); _bytes.extend_from_slice(_detail); }}
                _bytes.extend_from_slice(match_exception_message("\n\nGot value:", &{inspected}).as_bytes());
                _bytes }}"#
            )
        }
        BuiltinMessage::UndefinedFunction([module, function, arity, reason], ty) => format!(
            "undefined_function_message({value}.{module}, {value}.{function}, &{}, {value}.{reason}).into_bytes()",
            arity_text(&format!("{value}.{arity}"), ty, representation)
        ),
        BuiltinMessage::MatchField(kind, index, ty) => {
            let message = match_message(kind, &term(index, ty));
            format!("{message}.into_bytes()")
        }
        BuiltinMessage::Erlang {
            original: (index, ty),
            reason: (reason, reason_type),
        } => {
            let original = text(index, ty);
            let suffix = if reason_type.is_binary() {
                let bytes = if representation.owned_binary {
                    ".as_bytes()"
                } else {
                    ""
                };
                format!("_bytes.extend_from_slice({value}.{reason}{bytes});")
            } else {
                String::new()
            };
            format!(
                r#"{{ let mut _bytes = format!("Erlang error: {{}}", {original}).into_bytes(); {suffix} _bytes }}"#
            )
        }
        BuiltinMessage::CondClause => "COND_CLAUSE_MESSAGE.as_bytes().to_vec()".into(),
        BuiltinMessage::BadBoolean {
            operator,
            term: (index, ty),
        } => {
            format!(
                "bad_boolean_message({value}.{operator}, &({})).into_bytes()",
                term(index, ty)
            )
        }
    }
}

fn match_message(exception: MatchException, text: &str) -> String {
    match exception {
        MatchException::BadMap => format!("bad_map_message(&({text}))"),
        MatchException::BadFunction => format!("bad_function_message(&({text}))"),
        MatchException::Key => format!("key_error_message(&({text}))"),
        _ => {
            let description = exception
                .description()
                .expect("match exception description");
            format!("match_exception_message({description:?}, &({text}))")
        }
    }
}
