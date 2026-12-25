//! Translate expanded typespec attributes. An unsupported type belongs to
//! its function, so only reaching that contract produces a diagnostic.
use super::{module_name, number, tuple};
use crate::diagnostic::Span;
use crate::wire::{Spec, SpecType};
use exnative_eval::bigint::Big;
use exnative_expander::meta::{atom, get, list};
use exnative_expander::quoted::inspect_atom;
use exnative_syntax::term::{Integer, Term};
use std::collections::BTreeMap;

type Key = (String, usize);

pub(super) fn collect(
    attributes: &Term,
    file: &str,
    definitions: &[Term],
) -> Result<BTreeMap<Key, Vec<Spec>>, String> {
    let mut specs = BTreeMap::new();
    for attribute in list(attributes).ok_or("invalid typespecs")? {
        let [tag, location, kind, definition] = tuple(attribute) else {
            return Err("invalid attribute".into());
        };
        if atom(tag) != Some("attribute") || atom(kind) != Some("spec") {
            continue;
        }
        let [id, clauses] = tuple(definition) else {
            return Err("invalid spec".into());
        };
        let [name, arity] = tuple(id) else {
            return Err("invalid spec name".into());
        };
        let key = (
            atom(name).ok_or("invalid spec name")?.to_owned(),
            number(arity).ok_or("invalid spec arity")? as usize,
        );
        if key.0 == "__impl__" && key.1 == 1 && reflection_matches(id, clauses, definitions) {
            continue;
        }
        let line = number(location)
            .or_else(|| tuple(location).first().and_then(number))
            .ok_or("missing spec location")?;
        let span = Span {
            file: file.into(),
            line,
            column: 1,
            end_line: None,
            end_column: None,
        };
        let items = specs.entry(key).or_insert_with(Vec::new);
        for clause in list(clauses).ok_or("invalid spec clauses")? {
            items.push(signature(clause, span.clone()));
        }
    }
    Ok(specs)
}

fn named<'a>(term: &'a Term, name: &str) -> Option<&'a [Term]> {
    let [tag, _, ty, args] = tuple(term) else {
        return None;
    };
    if atom(tag) == Some("type") && atom(ty) == Some(name) {
        list(args)
    } else {
        None
    }
}

fn signature(form: &Term, span: Span) -> Spec {
    if let Some([arguments, result]) = named(form, "fun")
        && let Some(types) = named(arguments, "product")
    {
        Spec::Signature {
            span,
            arguments: types.iter().map(translate).collect(),
            result: translate(result),
        }
    } else {
        Spec::Unsupported {
            span,
            description: "bounded or unsupported function signature".into(),
        }
    }
}

fn atom_literal(term: &Term) -> Option<&str> {
    let [tag, _, value] = tuple(term) else {
        return None;
    };
    if atom(tag) == Some("atom") {
        atom(value)
    } else {
        None
    }
}

fn unsupported(description: impl Into<String>) -> SpecType {
    SpecType::Unsupported {
        description: description.into(),
    }
}

fn translate(term: &Term) -> SpecType {
    match tuple(term) {
        [tag, _, name, parameters] if atom(tag) == Some("type") => {
            let Some(name) = atom(name) else {
                return unsupported("typespec expression");
            };
            match (name, list(parameters)) {
                ("any" | "dynamic" | "term", Some([])) => SpecType::Any,
                ("atom", Some([])) => SpecType::Atom,
                ("pid", Some([])) => SpecType::Pid,
                ("reference", Some([])) => SpecType::Reference,
                ("binary", Some([])) => SpecType::Binary,
                ("float", Some([])) => SpecType::Float,
                ("integer", Some([])) => SpecType::Integer,
                ("non_neg_integer", Some([])) => SpecType::NonNegInteger,
                ("pos_integer", Some([])) => SpecType::PosInteger,
                ("neg_integer", Some([])) => SpecType::NegInteger,
                ("number", Some([])) => SpecType::Number,
                ("no_return", Some([])) => SpecType::NoReturn,
                ("tuple", Some(fields)) => SpecType::Tuple {
                    fields: fields.iter().map(translate).collect(),
                },
                ("list", Some([element])) => SpecType::List {
                    element: Box::new(translate(element)),
                },
                ("union", Some(types)) => SpecType::Union {
                    members: types.iter().map(translate).collect(),
                },
                ("map", None) if atom(parameters) == Some("any") => SpecType::AnyMap,
                ("map", Some([])) => SpecType::EmptyMap,
                ("map", Some(fields)) => {
                    if let [field] = fields
                        && let Some([key, value]) = named(field, "map_field_assoc")
                    {
                        SpecType::Map {
                            key: Box::new(translate(key)),
                            value: Box::new(translate(value)),
                        }
                    } else {
                        unsupported("multiple or required map fields")
                    }
                }
                _ => unsupported(format!("{name}()")),
            }
        }
        [tag, _, name, args] if atom(tag) == Some("user_type") => {
            if let (Some(name), Some(args)) = (atom(name), list(args)) {
                return unsupported(format!("{name}/{}", args.len()));
            }
            unsupported("typespec expression")
        }
        [tag, _, items] if atom(tag) == Some("remote_type") => {
            if let Some([module, name, args]) = list(items)
                && let (Some(module), Some(name), Some(args)) =
                    (atom_literal(module), atom_literal(name), list(args))
            {
                if module == "Elixir.String" && name == "t" && args.is_empty() {
                    return SpecType::Binary;
                }
                return unsupported(format!("{}.{name}/{}", module_name(module), args.len()));
            }
            unsupported("typespec expression")
        }
        [tag, _, Term::Integer(integer)] if atom(tag) == Some("integer") => {
            unsupported(match integer {
                Integer::Small(n) => n.to_string(),
                Integer::Big {
                    negative,
                    magnitude,
                } => Big::from_le_bytes(*negative, magnitude).to_decimal(),
            })
        }
        _ => unsupported(
            atom_literal(term)
                .and_then(inspect_atom)
                .unwrap_or_else(|| "typespec expression".into()),
        ),
    }
}

// Library, standalone and project modules are lowered before the target is
// selected. Keep an unsupported contract local to its function on native.
pub(super) fn native(functions: &mut [crate::wire::Function]) {
    fn restrict(ty: &mut SpecType) {
        match ty {
            SpecType::Pid | SpecType::Reference => {
                *ty = SpecType::Unsupported {
                    description: ty.to_string(),
                }
            }
            SpecType::Tuple { fields } | SpecType::Union { members: fields } => {
                fields.iter_mut().for_each(restrict)
            }
            SpecType::Map { key, value } => {
                restrict(key);
                restrict(value);
            }
            SpecType::List { element } => restrict(element),
            SpecType::Any
            | SpecType::Atom
            | SpecType::Binary
            | SpecType::Float
            | SpecType::Integer
            | SpecType::NonNegInteger
            | SpecType::PosInteger
            | SpecType::NegInteger
            | SpecType::Number
            | SpecType::NoReturn
            | SpecType::AnyMap
            | SpecType::EmptyMap
            | SpecType::Unsupported { .. } => {}
        }
    }
    for function in functions {
        for spec in &mut function.specs {
            if let Spec::Signature {
                arguments, result, ..
            } = spec
            {
                arguments.iter_mut().for_each(restrict);
                restrict(result);
            }
        }
    }
}

// Protocol reflection has two literal signatures. Check the generated
// clauses here while the input and return atoms are still available.
// Generic overloaded user contracts retain their normal diagnostic.
fn reflection_matches(id: &Term, clauses: &Term, definitions: &[Term]) -> bool {
    let Some(definition) = definitions.iter().find(|d| tuple(d).first() == Some(id)) else {
        return false;
    };
    let [_, kind, meta, bodies] = tuple(definition) else {
        return false;
    };
    if atom(kind) != Some("def") || get(meta, "context").and_then(atom) != Some("Elixir.Protocol") {
        return false;
    }
    let (Some(specs), Some(bodies)) = (list(clauses), list(bodies)) else {
        return false;
    };
    if specs.len() != 2 || bodies.len() != 2 {
        return false;
    }
    ["for", "protocol"].iter().all(|key| {
        let Some(value) = bodies.iter().find_map(|body| {
            let [_, args, guards, result] = tuple(body) else {
                return None;
            };
            let [arg] = list(args)? else { return None };
            if atom(arg) == Some(*key) && list(guards)?.is_empty() {
                atom(result)
            } else {
                None
            }
        }) else {
            return false;
        };
        specs.iter().any(|spec| {
            let Some([args, ret]) = named(spec, "fun") else {
                return false;
            };
            let Some([arg]) = named(args, "product") else {
                return false;
            };
            atom_literal(arg) == Some(*key) && atom_literal(ret) == Some(value)
        })
    })
}
