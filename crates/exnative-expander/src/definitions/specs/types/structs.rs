//! Struct types use the declared fields even when defstruct follows the type.

use exnative_syntax::term::Term;

use super::{TypeContext, annotation, atom_node, resolve_module, ty, type_form};
use crate::meta::{atom, list, triple};
use crate::{Expanded, dispatch, unsupported};

pub(super) fn struct_type(
    form: &Term,
    struct_mod: &Term,
    map_form: &Term,
    ctx: &mut TypeContext<'_>,
) -> Expanded<Term> {
    let Some((Term::Atom(map_op), map_meta, map_args)) = triple(map_form) else {
        return unsupported("a struct type without a map body");
    };
    let Some(items) = list(map_args).filter(|_| map_op == "%{}") else {
        return unsupported("a struct type without a map body");
    };
    let (_, meta, _) = triple(form).expect("struct type call");
    if triple(struct_mod).is_some_and(|(h, _, _)| atom(h) == Some("_")) {
        let Some(text) = crate::quoted::to_string(form) else {
            return crate::raise("Elixir.Kernel.TypespecError");
        };
        return crate::macro_error(
            meta,
            "Kernel.TypespecError",
            &format!("unexpected expression in typespec: {text}"),
        );
    }
    let module = resolve_module(struct_mod, ctx.env)?;
    let mut types = std::collections::BTreeMap::new();
    if let Some(declared) = crate::defstruct::fields(&module, ctx.env) {
        for (key, _, _) in declared {
            types.insert(key, None);
        }
    } else if let Some(declared) = crate::structs::fields(&module) {
        for (key, _, _) in declared {
            types.insert((*key).to_owned(), None);
        }
    } else {
        let name = dispatch::inspect_module(&module);
        return crate::macro_error(
            meta,
            "ArgumentError",
            &format!(
                "{name}.__struct__/1 is undefined, cannot expand struct {name}. Make sure the struct name is correct. If the struct name exists and is correct but it still cannot be found, you likely have cyclic module usage in your code"
            ),
        );
    }
    // Validate keys in source order. Keyword.get uses the first occurrence.
    for item in items {
        let Term::Tuple(pair) = item else {
            return unsupported("a map type field without a key-value pair");
        };
        let [Term::Atom(name), value] = pair.as_slice() else {
            return unsupported("a map type field without a key-value pair");
        };
        let Some(field) = types.get_mut(name) else {
            let Some(key) = crate::quoted::inspect_atom(name) else {
                return crate::raise("Elixir.Kernel.TypespecError");
            };
            let name = dispatch::inspect_module(&module);
            return crate::macro_error(
                meta,
                "Kernel.TypespecError",
                &format!("undefined field {key} on struct {name}"),
            );
        };
        field.get_or_insert(value);
    }
    let pos = annotation(map_meta);
    let field = |key: &str, value| {
        ty(
            pos.clone(),
            "map_field_exact",
            vec![atom_node(Term::int(0), key), value],
        )
    };
    let mut fields = Vec::with_capacity(types.len() + 1);
    fields.push(field("__struct__", atom_node(Term::int(0), &module)));
    for (name, form) in types {
        let value = match form {
            Some(form) => type_form(form, ctx)?,
            None => ty(Term::int(0), "term", vec![]),
        };
        fields.push(field(&name, value));
    }
    Ok(ty(pos, "map", fields))
}
