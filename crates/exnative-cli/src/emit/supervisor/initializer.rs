use super::{
    FactoryKind, FunctionId, Mapping, Representation, Shape, SupervisorPlan, Type, emit_child,
};
use crate::analysis::MapFieldAccess;
use crate::shapes::Repr;
use std::collections::BTreeMap;
use std::fmt::Write;

fn read(
    map: Type,
    subject: &str,
    key: &str,
    output: Option<Type>,
    repr: Representation<'_>,
) -> String {
    let Some(Shape::Map(Some((domain, storage)), Some(fields))) = repr.shapes.get(map) else {
        unreachable!()
    };
    let field = fields[key];
    let op = MapFieldAccess::Map {
        domain: *domain,
        storage: *storage,
        field,
    };
    let access =
        super::super::case::field_lookup(&op, subject, Type::ATOM, output.unwrap_or(field), repr);
    format!("{{ let _key = {key:?}; ({access}).ok_or_else(_invalid)? }}")
}

// Build factories inside the registered supervisor. The values are
// produced by the compiled init/1, including all child_spec/1 effects.
pub(super) fn ready<'a>(
    plan: &'a SupervisorPlan,
    flags: Type,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    repr: Representation<'_>,
) {
    rust.push_str(r#"let _invalid = || <ActorExitReason as actor_runtime::ExitReason>::atom("badarg"); let flags = &initialized.1.0; "#);
    let init = plan.initialize.as_ref().expect("module initializer");
    let option = |key: &str, ty: Type, default: &str| {
        if !matches!(repr.shapes.get(flags),Some(Shape::Map(_,Some(keys))) if keys.contains_key(key))
        {
            return default.to_owned();
        }
        let value = read(flags, "flags", key, Some(init.field), repr);
        let pattern = repr.shapes.pattern_for("valid", init.field, ty).unwrap();
        format!(
            r#"match {value} {{ {pattern} => valid, bad => return Err(failure("supervisor_data", "invalid_{key}", bad)) }}"#
        )
    };
    let strategy = option("strategy", Type::ATOM, r#""one_for_one""#);
    let shutdown = option("auto_shutdown", Type::ATOM, r#""never""#);
    let number = |key: &str, value: String, category: &str, positive: bool| {
        let invalid = repr.shapes.convert("raw", Type::Integer, init.field);
        // The supervisor accepts nonnegative integers of any width. Values
        // beyond u64 also exceed OTP's receive timeout limit on shutdown.
        let narrow = if repr.bigint {
            "match &raw { Integer::Small(n) => u64::try_from(*n).ok(), Integer::Big(n) if **n > IBig::from(0) => Some(u64::try_from(&**n).unwrap_or(u64::MAX)), _ => None }"
        } else {
            "u64::try_from(raw).ok()"
        };
        let guard = if !positive { "" } else { " if n > 0" };
        format!(
            r#"{{ let raw = {value}; match {narrow} {{ Some(n){guard} => n, _ => return Err(failure("{category}", "invalid_{key}", {invalid})) }} }}"#
        )
    };
    let flag = |key, default| {
        let default = if repr.bigint {
            format!("Integer::Small({default})")
        } else {
            format!("{default}i64")
        };
        let value = option(key, Type::Integer, &default);
        number(key, value, "supervisor_data", key == "period")
    };
    let intensity = flag("intensity", 1);
    let period = flag("period", 5);
    let reason = repr.shapes.convert(
        "crate::ExnShared::new((kind, crate::ExnShared::new((detail, value))))",
        init.error,
        repr.actor_exit,
    );
    let [kind, detail, value] =
        ["kind", "detail", "value"].map(|name| crate::emit::unread::or_wildcard(name, &reason));
    let atom = |value: &str| repr.shapes.convert(value, Type::ATOM, init.field);
    let invalid_strategy = atom("value");
    let invalid_shutdown = atom("shutdown");
    write!(
        rust,
        r#"let failure = |{kind}, {detail}, {value}| ActorExitReason({reason}); "#
    )
    .unwrap();
    write!(
        rust,
        r#"
    let strategy = match {strategy} {{
        "one_for_one" => supervisor::Strategy::OneForOne,
        "one_for_all" => supervisor::Strategy::OneForAll,
        "rest_for_one" => supervisor::Strategy::RestForOne,
        value => return Err(failure("supervisor_data", "invalid_strategy", {invalid_strategy})),
    }};
    let max_restarts = usize::try_from({intensity}).unwrap_or(usize::MAX);
    let max_seconds = {period};
    let shutdown = {shutdown};
    if !matches!(shutdown, "never" | "any_significant" | "all_significant") {{
        return Err(failure("supervisor_data", "invalid_auto_shutdown", {invalid_shutdown}));
    }}
    let settings = supervisor::Options {{strategy,max_restarts,max_seconds}};
 "#
    )
    .unwrap();
    let Some((ready, layout)) = init
        .ready
        .as_ref()
        .and_then(|ready| Some((ready, ready.child?)))
    else {
        rust.push_str("Ok(Some((Vec::new(),settings)))");
        return;
    };
    rust.push_str("let mut children = Vec::new(); ");
    let union = match repr.shapes.layout(layout) {
        (Repr::Shape(id), Some(Shape::Union(_))) => Some(id),
        _ => None,
    };
    rust.push_str(
        "let mut ids = std::collections::BTreeSet::new(); for child in initialized.1.1.iter() { ",
    );
    if union.is_some() {
        rust.push_str("match child { ");
    }
    for (variant, (layout, factories)) in ready.factories.iter().enumerate() {
        let layout = *layout;
        if let Some(id) = union {
            write!(rust, "Shape{id}::V{variant}(child) => {{ ").unwrap();
        }
        let start = read(layout, "child", "start", None, repr);
        let id = read(layout, "child", "id", Some(Type::ATOM), repr);
        if factories.clone().next().is_some_and(|index| {
            matches!(
                plan.children[index].shutdown,
                crate::analysis::ChildShutdown::FromSpec { .. }
            )
        }) {
            let raw = read(layout, "child", "shutdown", Some(Type::Integer), repr);
            let value = number("shutdown", raw, "start_spec", false);
            write!(
                rust,
                "let _shutdown = supervisor::Shutdown::Graceful(Some({value})); "
            )
            .unwrap();
        }
        let duplicate = atom("_child_id");
        write!(rust, "let _child_id = {id}; if !ids.insert(_child_id) {{ return Err(failure(\"start_spec\", \"duplicate_child_name\", {duplicate})); }} let start = {start}; ").unwrap();
        let select = factories.len() > 1;
        if select {
            rust.push_str("match start.2.len() { ");
        }
        for factory in factories.clone() {
            let spec = &plan.children[factory];
            let arity = spec.arguments.inputs().len();
            if select {
                write!(rust, "{arity} => {{ ").unwrap();
            }
            if arity > 0 {
                write!(
                    rust,
                    "let (args,_) = start.2.match_prefix::<{arity}>(true).ok_or_else(_invalid)?; "
                )
                .unwrap();
                let Some(Shape::Map(_, Some(fields))) = repr.shapes.get(layout) else {
                    unreachable!()
                };
                let Some(Shape::Tuple(parts)) = repr.shapes.get(fields["start"]) else {
                    unreachable!()
                };
                let element = repr
                    .shapes
                    .list_element(parts[2])
                    .flatten()
                    .expect("nonempty startup arguments");
                for (index, input) in spec.arguments.inputs().iter().enumerate() {
                    let value = format!("args[{index}].clone()");
                    let value = if repr.shapes.same_repr(element, input.ty) {
                        value
                    } else {
                        let narrow =
                            super::super::tail::narrow_result(element, input.ty, repr.shapes);
                        format!("{{ let _result = {value}; {narrow} }}")
                    };
                    write!(rust, "let _input{factory}_{index} = {value}; ").unwrap();
                }
            }
            rust.push_str("children.push(");
            emit_child(
                spec,
                FactoryKind::Supervisor(factory),
                indices,
                rust,
                line,
                mappings,
                repr,
            );
            rust.push_str("); ");
            if select {
                rust.push_str("} ");
            }
        }
        if select {
            rust.push_str("_ => return Err(_invalid()), } ");
        }
        if union.is_some() {
            rust.push_str("} ");
        }
    }
    if union.is_some() {
        rust.push_str("} ");
    }
    rust.push_str("} ");
    rust.push_str("Ok(Some((children,settings)))");
}
