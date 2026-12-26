use super::{Mapping, Representation, equality, expression, list_element, list_iteration};
use crate::analysis::list_myers::NestedDiff;
use crate::analysis::{ExprKind, FunctionId, TypedExpr};
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub(super) fn emit<'a>(
    expr: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let ExprKind::ListMyers {
        left,
        right,
        domains,
        element,
        pair,
        nested,
    } = &expr.kind
    else {
        unreachable!("list diff emitter requires a list diff node");
    };
    rust.push_str("{ let _left = ");
    super::case::operand(left, indices, rust, line, mappings, representation);
    rust.push_str("; let _right = ");
    super::case::operand(right, indices, rust, line, mappings, representation);
    if let Some(diff) = nested {
        rust.push_str("; let _diff_callback = ");
        expression(
            &diff.callback,
            indices,
            rust,
            line,
            mappings,
            representation,
        );
    }
    let Some(element) = *element else {
        rust.push_str("; List::from_array([]) }");
        return;
    };
    let shapes = representation.shapes;
    let element_name = representation.rust_type(element);
    for (index, (name, source)) in [("_left", left), ("_right", right)].iter().enumerate() {
        write!(rust, "; let _items_{index}: Vec<{element_name}> = ").unwrap();
        if let (domain, Some(item)) = &domains[index] {
            write!(rust, "{{ let _source = {name}; (").unwrap();
            list_iteration(rust, source.ty, domain, shapes);
            let converted = shapes.convert("item", *item, element);
            write!(rust, ").map(|item| {converted}).collect() }}").unwrap();
        } else {
            rust.push_str("Vec::new()");
        }
    }
    let compare = equality::function_name(true, shapes.repr(element), shapes.repr(element));
    let Some(diff) = nested.as_deref().filter(|diff| diff.computation.is_some()) else {
        write!(rust, "; List::from_values(list_myers(&_items_0, &_items_1, {compare}).into_iter().map(|(tag, items)| crate::ExnShared::new((tag, List::from_values(items.into_iter()))))) }}").unwrap();
        return;
    };
    write!(
        rust,
        "; let _script = nested_list_myers::nested_edits(&_items_0, &_items_1, {compare}, "
    )
    .unwrap();
    nested_callback(diff, indices, rust, line, mappings, representation);
    rust.push_str(")?; List::from_values(_script.into_iter().map(|chunk| match chunk { ");
    let script_item = list_element(expr.ty, shapes).expect("diff script has item layout");
    let plain = shapes.convert(
        "crate::ExnShared::new((kind.name(), List::from_values(items.into_iter().cloned())))",
        pair.expect("plain script has a tuple layout"),
        script_item,
    );
    write!(
        rust,
        "nested_list_myers::Chunk::Items(kind, items) => {plain}, "
    )
    .unwrap();
    if let Some((_, fragment)) = diff.fragment {
        let nested = shapes.convert(
            "crate::ExnShared::new((\"diff\", script))",
            fragment,
            script_item,
        );
        write!(
            rust,
            "nested_list_myers::Chunk::Difference(script) => {nested}, "
        )
        .unwrap();
    } else {
        rust.push_str("nested_list_myers::Chunk::Difference(_) => unreachable!(\"no nested script returned\"), ");
    }
    rust.push_str("})) }");
}

fn nested_callback<'a>(
    diff: &'a NestedDiff,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let shapes = representation.shapes;
    let computation = diff
        .computation
        .as_ref()
        .expect("nonempty nested comparison");
    let result = diff.fragment.map(|(layout, _)| layout);
    let result_name = result.map_or_else(|| "()".into(), |ty| representation.rust_type(ty));
    write!(rust, "|_diff_left, _diff_right| -> Result<Option<{result_name}>, RuntimeError> {{ let _diff_result = ").unwrap();
    expression(computation, indices, rust, line, mappings, representation);
    rust.push_str("; Ok(match _diff_result { ");
    for &member in shapes.alternatives(&computation.ty) {
        let pattern = shapes
            .pattern_for("script", computation.ty, member)
            .expect("valid callback result");
        if member.is_atom() {
            let other = shapes
                .pattern_for("_", computation.ty, member)
                .expect("valid callback result");
            write!(rust, "{pattern} if matches!(script, \"nil\" | \"false\") => None, {other} => return Err(RuntimeError::BifArgument(\"\")), ").unwrap();
        } else {
            let value = shapes.convert("script", member, result.expect("nested script layout"));
            write!(rust, "{pattern} => Some({value}), ").unwrap();
        }
    }
    rust.push_str("}) }");
}
