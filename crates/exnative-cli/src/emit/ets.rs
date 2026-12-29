use super::{Representation, Shape, Type, map_keys, unread};
use crate::analysis::{EtsCall, EtsOperation};
use crate::emit::owned;
use crate::shapes::Repr;
use std::fmt::Write;

const BAD_OPTION: &str =
    r#"return Err(RuntimeError::BifArgument("  * 2nd argument: invalid options\n"))"#;

pub(super) fn operation(call: &EtsCall, result: Type, rep: Representation<'_>) -> String {
    if call.operation == EtsOperation::SelectMany {
        let Some(projection) = call.projection else {
            return if rep.shapes.is_empty_list(call.args[1].ty) {
                "List::from_array([])".to_owned()
            } else {
                "return Err(RuntimeError::UnsupportedEtsMatchExpression)".to_owned()
            };
        };
        let specification = map_keys::identity("&_ets_arg1", call.args[1].ty, rep);
        let selected = projected_table(call.operation, projection, rep);
        let collect = dispatch(
            "_ets_arg0",
            call.args[0].ty,
            rep,
            |references, ty| match rep.shapes.list_element(ty) {
                Some(None) => "()".to_owned(),
                Some(Some(reference)) if rep.shapes.same_repr(reference, call.reference) => {
                    format!(
                        "{{ for reference in {references}.iter() {{
                         let table = actor_runtime::TableIdentifier::Reference(*reference);
                         for value in {selected}? {{ values.push(value?); }}
                     }} }}"
                    )
                }
                _ => "return Err(RuntimeError::UnsupportedEtsMatchExpression)".to_owned(),
            },
        );
        return format!(
            "let input = {specification};
             let mut values = Vec::new();
             {collect};
             List::from_values(values.into_iter())"
        );
    }
    if call.operation == EtsOperation::New {
        let settings = options("_ets_arg1", call.args[1].ty, rep);
        let table = |value: &str, ty| {
            if rep
                .shapes
                .contains_repr(rep.shapes.alternatives(&result), ty)
            {
                rep.shapes.convert(value, ty, result)
            } else {
                r#"unreachable!("ETS table identity agrees with the compiled options")"#.into()
            }
        };
        let named = table("name", Type::ATOM);
        let reference = table("reference", call.reference);
        let created = table_result(&format!("_actor.create_table(_ets_arg0, {settings})"));
        let name = unread::or_wildcard("name", &named);
        let identity = unread::or_wildcard("reference", &reference);
        return format!(
            "match {created} {{
                actor_runtime::TableIdentifier::Named({name}) => {named},
                actor_runtime::TableIdentifier::Reference({identity}) => {reference},
            }}"
        );
    }

    let table = dispatch("_ets_arg0", call.args[0].ty, rep, |value, ty| {
        match (ty, rep.shapes.get(ty)) {
            (Type::Atom(_), _) => format!("actor_runtime::TableIdentifier::Named({value})"),
            (_, Some(Shape::ActorReference)) => {
                format!("actor_runtime::TableIdentifier::Reference({value})")
            }
            _ => "return Err(RuntimeError::BifArgument(TABLE_TYPE))".into(),
        }
    });
    let operation = match call.operation {
        EtsOperation::MatchObject => {
            let pattern = map_keys::identity("&_ets_arg1", call.args[1].ty, rep);
            let selected = table_result(
                "_actor.select_table(table, || {
                    ets_pattern_variables(&pattern.0, &mut std::collections::BTreeSet::new())
                        .map_err(|()| RuntimeError::BifArgument(\"\"))
                }, |(), object, row| ets_pattern_matches(&pattern.0, object).then(|| row.clone()))",
            );
            if rep.ets_row.is_some() {
                format!("let pattern = {pattern}; List::from_values({selected}?.into_iter())")
            } else {
                format!("let pattern = {pattern}; let _ = {selected}?; ()")
            }
        }
        EtsOperation::Lookup | EtsOperation::Take => {
            let runtime = if call.operation == EtsOperation::Lookup {
                "lookup_table"
            } else {
                "take_table"
            };
            let lookup = keyed(runtime, call.args[1].ty, rep);
            format!("List::from_values({lookup}.into_iter())")
        }
        EtsOperation::LookupElement { .. } => lookup_element(call, result, rep),
        EtsOperation::Member => {
            let member = keyed("member_table", call.args[1].ty, rep);
            format!("if {member} {{ \"true\" }} else {{ \"false\" }}")
        }
        EtsOperation::DeleteTable => {
            let delete = table_result("_actor.delete_table(table)");
            format!("{delete}; \"true\"")
        }
        EtsOperation::Delete => {
            let delete = keyed("delete_table_key", call.args[1].ty, rep);
            format!("{delete}; \"true\"")
        }
        EtsOperation::DeleteObject => {
            let delete = dispatch("_ets_arg1", call.args[1].ty, rep, |value, ty| {
                let object = map_keys::identity(&format!("&{value}"), ty, rep);
                table_result(&format!(
                    "_actor.delete_table_object(table, ets_tuple_field, &({object}).0)"
                ))
            });
            format!("{delete}; \"true\"")
        }
        EtsOperation::MatchDelete => {
            let pattern = map_keys::identity("&_ets_arg1", call.args[1].ty, rep);
            let delete = table_result(
                "_actor.match_delete_table(table, || {
                    ets_pattern_variables(&pattern.0, &mut std::collections::BTreeSet::new())
                        .map_err(|()| RuntimeError::BifArgument(\"  * 2nd argument: not a valid match specification\\n\"))
                }, |(), object| ets_pattern_matches(&pattern.0, object))",
            );
            format!("let pattern = {pattern}; {delete}?; \"true\"")
        }
        EtsOperation::Match | EtsOperation::Select => {
            let specification = map_keys::identity("&_ets_arg1", call.args[1].ty, rep);
            if let Some(projection) = call.projection {
                let selected = projected_table(call.operation, projection, rep);
                return format!(
                    "let table = {table};
                     let input = {specification};
                     let values = {selected}?.into_iter().collect::<Result<Vec<_>, _>>()?;
                     List::from_values(values.into_iter())"
                );
            }
            let selected = table_result(
                "_actor.select_table(table, || EtsMatchSpec::parse(&input.0)?.returning_objects(),
                    |specification, object, row| specification.evaluate(object).map(|_| row.clone()))",
            );
            if rep.ets_row.is_some() {
                format!(
                    "let input = {specification};
                    List::from_values({selected}?.into_iter())"
                )
            } else {
                format!(
                    "let input = {specification};
                    let _ = {selected}?;
                    ()"
                )
            }
        }
        EtsOperation::SelectCount | EtsOperation::SelectDelete => {
            let specification = map_keys::identity("&_ets_arg1", call.args[1].ty, rep);
            let method = if call.operation == EtsOperation::SelectCount {
                "count_table_matches"
            } else {
                "match_delete_table"
            };
            let call = table_result(&format!(
                "_actor.{method}(table, || EtsMatchSpec::parse(&input.0),
                    |specification, object| specification.qualifies(object))"
            ));
            let count = if rep.bigint {
                "Integer::Small(count as i64)"
            } else {
                "count as i64"
            };
            format!(
                "let input = {specification};
                let count = {call}?;
                {count}"
            )
        }
        EtsOperation::Info => info(call, result, rep),
        // Nobody reads the second atom. The analysis has checked that.
        EtsOperation::Exists => {
            r#"if _actor.table_info(table).is_some() { "defined" } else { "undefined" }"#.into()
        }
        EtsOperation::Insert | EtsOperation::InsertNew => {
            let rows = records("_ets_arg1", call.args[1].ty, rep);
            let insert = table_result(&format!(
                "_actor.insert_table(table, {rows}, ets_tuple_field, {})",
                call.operation == EtsOperation::InsertNew,
            ));
            format!("if {insert} {{ \"true\" }} else {{ \"false\" }}")
        }
        EtsOperation::New | EtsOperation::SelectMany => {
            unreachable!("handled separately")
        }
    };
    format!("let table = {table}; {operation}")
}

fn projected_table(operation: EtsOperation, projection: Type, rep: Representation<'_>) -> String {
    // match/2 synthesizes the guards and body. Only the pattern came
    // from the caller, so OTP reports badarg without select/2 details.
    // Parse inside select_table to preserve table error precedence.
    let parse = if operation == EtsOperation::Match {
        r#"EtsMatchSpec::parse(&input.0).map_err(|_| RuntimeError::BifArgument(""))"#
    } else {
        "EtsMatchSpec::parse(&input.0)"
    };
    let value = super::ets_projection::decode("term.as_ref()", projection, rep);
    table_result(&format!(
        "_actor.select_table(table, || {parse},
             |specification, object, _row| specification.evaluate(object)
             .map(|term| {value}.ok_or(RuntimeError::UnsupportedEtsMatchExpression)))"
    ))
}

fn keyed(function: &str, ty: Type, rep: Representation<'_>) -> String {
    let key = map_keys::identity("&_ets_arg1", ty, rep);
    table_result(&format!("_actor.{function}(table, ({key}).0)"))
}

const LOOKUP_POSITION_ERROR: &str = r#"RuntimeError::BifArgument("  * 3rd argument: position is greater than the size of the object\n")"#;

fn lookup_element(call: &EtsCall, result: Type, rep: Representation<'_>) -> String {
    const RANGE: &str = r#"RuntimeError::BifArgument("  * 3rd argument: out of range\n")"#;
    const INTEGER: &str = r#"RuntimeError::BifArgument("  * 3rd argument: not an integer\n")"#;
    const KEY: &str = "RuntimeError::BifArgument(TABLE_KEY)";
    let index = dispatch("_ets_arg2", call.args[2].ty, rep, |value, ty| {
        if !ty.is_integer() {
            format!("return Err({INTEGER})")
        } else if rep.bigint {
            format!(
                "match {value} {{
                    Integer::Small(position) => position,
                    Integer::Big(position) if position.as_ref() > &IBig::from(0) =>
                        return Err({LOOKUP_POSITION_ERROR}),
                    Integer::Big(_) => return Err({RANGE}),
                }}"
            )
        } else {
            value.into()
        }
    });
    let lookup = keyed("lookup_with_kind", call.args[1].ty, rep);
    let missing = call.args.get(3).map_or_else(
        || format!("return Err({KEY})"),
        |default| rep.shapes.convert("_ets_arg3", default.ty, result),
    );
    let found = call.element.map_or_else(
        || format!("return Err({LOOKUP_POSITION_ERROR})"),
        |(element, list)| lookup_found_elements(call, element, list, result, rep),
    );
    let kind = unread::or_wildcard("kind", &found);
    format!(
        "let position: i64 = {index};
        if position <= 0 {{ return Err({RANGE}); }}
        let ({kind}, rows) = {lookup};
        if rows.is_empty() {{ {missing} }} else {{ {found} }}"
    )
}

fn lookup_found_elements(
    call: &EtsCall,
    element: Type,
    list: Type,
    result: Type,
    rep: Representation<'_>,
) -> String {
    let row = rep.ets_row.expect("an element implies an ETS layout");
    let extract = dispatch("_object", row, rep, |value, row| {
        let Some(Shape::Tuple(fields)) = rep.shapes.get(row) else {
            unreachable!("ETS object fields are tuples");
        };
        let mut code = String::from("match position { ");
        for (index, &field) in fields.iter().enumerate() {
            let position = index + 1;
            if let crate::analysis::ExprKind::Integer(known) = call.args[2].kind
                && usize::try_from(known) != Ok(position)
            {
                continue;
            }
            let field = rep.shapes.convert(
                &owned(&format!("{value}.{index}"), field, rep),
                field,
                element,
            );
            write!(code, "{position} => Ok({field}), ").unwrap();
        }
        write!(code, "_ => Err({LOOKUP_POSITION_ERROR}), }}").unwrap();
        code
    });
    let list_value = rep
        .shapes
        .convert("List::from_values(fields)", list, result);
    let single = rep.shapes.convert(
        "fields.next().expect(\"existing ETS key\")",
        element,
        result,
    );
    format!(
        "let values = rows.into_iter().map(|_object| {extract}).collect::<Result<Vec<_>, RuntimeError>>()?;
        let mut fields = values.into_iter();
        match kind {{
            actor_runtime::TableKind::Set | actor_runtime::TableKind::OrderedSet(_) => {single},
            actor_runtime::TableKind::Bag | actor_runtime::TableKind::DuplicateBag => {list_value},
        }}"
    )
}

fn info(call: &EtsCall, result: Type, rep: Representation<'_>) -> String {
    let mut fields = String::new();
    let types = rep.shapes.alternatives(&result);
    if types.iter().any(|ty| ty.is_integer()) {
        for item in ["size", "keypos"] {
            let integer = if rep.bigint {
                format!("Integer::Small({item} as i64)")
            } else {
                format!("{item} as i64")
            };
            let value = rep.shapes.convert(&integer, Type::Integer, result);
            write!(fields, "Some(\"{item}\") => {value}, ").unwrap();
        }
    }
    if let Some(&pid) = types
        .iter()
        .find(|&&ty| matches!(rep.shapes.get(ty), Some(Shape::ActorPid)))
    {
        let owner = rep.shapes.convert("owner", pid, result);
        write!(fields, "Some(\"owner\") => {owner}, ").unwrap();
    }
    let missing = rep.shapes.convert("\"undefined\"", Type::ATOM, result);
    let name = rep.shapes.convert("name", Type::ATOM, result);
    write!(fields, "Some(\"name\") => {name}, ").unwrap();
    let item = rep.project_operand("_ets_arg1", call.args[1].ty, Type::ATOM);
    let [owner, size, keypos] =
        ["owner", "size", "keypos"].map(|name| unread::or_wildcard(name, &fields));
    format!(
        "match _actor.table_info(table) {{
            None => {missing},
            Some(({owner}, {size}, {keypos}, name)) => match {item} {{
                {fields}
                _ => return Err(RuntimeError::BifArgument(\"  * 2nd argument: invalid ETS information item\\n\")),
            }},
        }}"
    )
}

fn table_result(call: &str) -> String {
    format!(
        "({call}).map_err(|error| match error {{
            actor_runtime::TableError::SystemLimit => RuntimeError::SystemLimit,
            actor_runtime::TableError::InvalidObject => RuntimeError::BifArgument(\"\"),
            actor_runtime::TableError::NameTaken => RuntimeError::BifArgument(\"  * 1st argument: table name already exists\\n\"),
            actor_runtime::TableError::UnknownTable => RuntimeError::BifArgument(TABLE_MISSING),
            actor_runtime::TableError::Access => RuntimeError::BifArgument(TABLE_ACCESS),
        }})?"
    )
}

fn records(value: &str, ty: Type, rep: Representation<'_>) -> String {
    dispatch(value, ty, rep, |value, ty| {
        match rep.shapes.list_element(ty) {
            Some(None) => "Vec::new()".into(),
            Some(Some(row)) => {
                let encoding = encode_record(&owned("*_row", row, rep), row, rep);
                format!("{value}.iter().map(|_row| {encoding}).collect::<Vec<_>>()")
            }
            None => format!("vec![{}]", encode_record(value, ty, rep)),
        }
    })
}

fn encode_record(value: &str, ty: Type, rep: Representation<'_>) -> String {
    let row = dispatch("_ets_row", ty, rep, |value, ty| {
        let identity = map_keys::identity(&format!("&{value}"), ty, rep);
        let object = rep
            .shapes
            .convert(value, ty, rep.ets_row.expect("storage layout"));
        format!("actor_runtime::TableObject::new(({identity}).0, {object})")
    });
    format!("{{ let _ets_row = {value}; {row} }}")
}

fn options(value: &str, ty: Type, rep: Representation<'_>) -> String {
    const DEFAULT: &str = "actor_runtime::TableOptions {
        named: false,
        keypos: 1,
        kind: actor_runtime::TableKind::Set,
        protection: actor_runtime::Protection::Protected,
    }";
    dispatch(value, ty, rep, |value, ty| {
        match rep.shapes.list_element(ty) {
            Some(None) => DEFAULT.into(),
            Some(Some(element)) => {
                let option = dispatch("_option", element, rep, |value, ty| {
                    if ty.is_atom() {
                        format!(
                        "match *{value} {{
                            \"named_table\" => settings.named = true,
                            \"set\" => settings.kind = actor_runtime::TableKind::Set,
                            \"ordered_set\" => settings.kind = actor_runtime::TableKind::OrderedSet(|left, right| ets_term_cmp(left, right, false)),
                            \"bag\" => settings.kind = actor_runtime::TableKind::Bag,
                            \"duplicate_bag\" => settings.kind = actor_runtime::TableKind::DuplicateBag,
                            \"public\" => settings.protection = actor_runtime::Protection::Public,
                            \"protected\" => settings.protection = actor_runtime::Protection::Protected,
                            \"private\" => settings.protection = actor_runtime::Protection::Private,
                            \"compressed\" => (),
                            _ => {BAD_OPTION},
                        }}"
                    )
                    } else if let Some(Shape::Tuple(fields)) = rep.shapes.get(ty)
                        && let [key, flag] = fields.as_slice()
                    {
                        let key = rep.project_operand(
                            &owned(&format!("{value}.0"), *key, rep),
                            *key,
                            Type::ATOM,
                        );
                        let position = rep.project_operand(
                            &owned(&format!("{value}.1"), *flag, rep),
                            *flag,
                            Type::Integer,
                        );
                        let number = if rep.bigint { "Integer::Small(n)" } else { "n" };
                        let flag = rep.project_operand(
                            &owned(&format!("{value}.1"), *flag, rep),
                            *flag,
                            Type::ATOM,
                        );
                        format!(
                        "match ({key}, {flag}, {position}) {{
                            (Some(\"keypos\"), _, Some({number})) if (1..=i32::MAX as i64).contains(&n) => settings.keypos = n as usize,
                            (Some(\"read_concurrency\" | \"write_concurrency\" | \"decentralized_counters\"), Some(\"true\" | \"false\"), _) => (),
                            (Some(\"write_concurrency\"), Some(\"auto\"), _) => (),
                            _ => {BAD_OPTION},
                        }}"
                    )
                    } else {
                        BAD_OPTION.into()
                    }
                });
                format!(
                    "{{ let mut settings = {DEFAULT}; for _option in {value}.iter() {{ {option} }} settings }}"
                )
            }
            None => BAD_OPTION.into(),
        }
    })
}

fn dispatch(
    value: &str,
    ty: Type,
    rep: Representation<'_>,
    branch: impl Fn(&str, Type) -> String,
) -> String {
    if let (Repr::Shape(id), Some(Shape::Union(members))) = rep.shapes.layout(ty) {
        let mut code = format!("match {value} {{ ");
        for (index, &member) in members.iter().enumerate() {
            let action = branch("_member", member);
            write!(code, "Shape{id}::V{index}(_member) => {action}, ").unwrap();
        }
        code.push('}');
        code
    } else {
        branch(value, ty)
    }
}
