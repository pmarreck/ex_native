//! Translate expanded typespec attributes. An unsupported type belongs to
//! its function, so only reaching that contract produces a diagnostic.
use super::{module_name, number, tuple};
use crate::diagnostic::Span;
use crate::wire::{Spec, SpecRoot, SpecType};
use exnative_eval::bigint::Big;
use exnative_expander::meta::{atom, get, list};
use exnative_syntax::term::{Integer, Term};
use std::collections::{BTreeMap, BTreeSet};

type Key = (String, usize);

#[cfg(test)]
mod tests;

pub(super) fn collect(
    attributes: &Term,
    file: &str,
    definitions: &[Term],
) -> Result<BTreeMap<Key, Vec<Spec>>, String> {
    let mut specs = BTreeMap::new();
    let attributes = list(attributes).ok_or("invalid typespecs")?;
    // Types follow signatures in the payload. Read the entire module
    // before resolving even the first spec. Keep unresolved and recursive
    // contracts local to the functions that use them.
    let mut aliases = BTreeMap::new();
    for attribute in attributes {
        if let [tag, _, kind, declaration] = tuple(attribute)
            && atom(tag) == Some("attribute")
            && matches!(atom(kind), Some("type" | "opaque"))
            && let [name, body, params] = tuple(declaration)
            && let Some([]) = list(params)
        {
            let name = atom(name).ok_or("invalid type name")?;
            if aliases.insert(name, body).is_some() {
                return Err(format!("duplicate type {name}/0"));
            }
        }
    }
    let mut resolver = Resolver {
        aliases,
        roots: BTreeMap::new(),
        active: BTreeSet::new(),
        recursive: BTreeSet::new(),
        remaining: 16_384,
    };
    for attribute in attributes {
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
            items.push(signature(clause, span.clone(), &mut resolver));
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

fn signature(form: &Term, span: Span, resolver: &mut Resolver<'_>) -> Spec {
    let parsed = (|| {
        if let Some([arguments, result]) = named(form, "fun")
            && let Some(types) = named(arguments, "product")
        {
            return Ok(Spec::Signature {
                span: span.clone(),
                arguments: types
                    .iter()
                    .map(|ty| resolver.root(ty))
                    .collect::<Result<_, _>>()?,
                result: resolver.root(result)?,
            });
        }
        Err("bounded or unsupported function signature".into())
    })();
    parsed.unwrap_or_else(|description| Spec::Unsupported { span, description })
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

fn unsupported(description: impl Into<String>) -> Result<SpecType, String> {
    Err(description.into())
}

// Both input and output can share an alias many times. Charge every
// expanded node to one module budget and stop at the first failure.
// Ordinary signatures without aliases remain independent of that budget.
struct Resolver<'a> {
    roots: BTreeMap<&'a str, SpecRoot>,
    aliases: BTreeMap<&'a str, &'a Term>,
    active: BTreeSet<&'a str>,
    recursive: BTreeSet<&'a str>,
    remaining: usize,
}

impl Resolver<'_> {
    // Share complete arguments and results, but keep charging for
    // nested expansions. Reusing cached subtrees inside an alias could
    // otherwise leave exponential work for consumers of the type.
    fn root(&mut self, term: &Term) -> Result<SpecRoot, String> {
        if let [tag, _, name, args] = tuple(term)
            && atom(tag) == Some("user_type")
            && let Some([]) = list(args)
            && let Some(name) = atom(name)
            && let Some((&key, _)) = self.aliases.get_key_value(name)
        {
            if let Some(root) = self.roots.get(key) {
                return Ok(root.clone());
            }
            let root = SpecRoot::from(self.translate(term, 0)?);
            self.roots.insert(key, root.clone());
            return Ok(root);
        }
        self.translate(term, 0).map(SpecRoot::from)
    }

    fn translate(&mut self, term: &Term, depth: usize) -> Result<SpecType, String> {
        if depth >= 64 {
            return unsupported("type expansion too deep");
        }
        if !self.active.is_empty() {
            self.remaining = self
                .remaining
                .checked_sub(1)
                .ok_or("type expansion too large")?;
        }
        let mut translate = |ty: &Term| self.translate(ty, depth + 1);
        Ok(match tuple(term) {
            [tag, _, name, parameters] if atom(tag) == Some("type") => {
                let Some(name) = atom(name) else {
                    return unsupported("typespec expression");
                };
                match (name, list(parameters)) {
                    ("any" | "dynamic" | "term", Some([])) => SpecType::Any,
                    ("atom" | "module", Some([])) => SpecType::Atom,
                    ("boolean", Some([])) => SpecType::Union {
                        members: ["true", "false"]
                            .map(|name| SpecType::LiteralAtom { name: name.into() })
                            .into(),
                    },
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
                        fields: fields.iter().map(translate).collect::<Result<_, _>>()?,
                    },
                    ("list", Some([element])) => SpecType::List {
                        element: Box::new(translate(element)?),
                    },
                    ("union", Some(types)) => SpecType::Union {
                        members: types.iter().map(translate).collect::<Result<_, _>>()?,
                    },
                    ("map", None) if atom(parameters) == Some("any") => SpecType::AnyMap,
                    ("map", Some([])) => SpecType::EmptyMap,
                    ("map", Some(fields)) => {
                        if let [field] = fields
                            && let Some([key, value]) = named(field, "map_field_assoc")
                        {
                            SpecType::Map {
                                key: Box::new(translate(key)?),
                                value: Box::new(translate(value)?),
                            }
                        } else {
                            return unsupported("multiple or required map fields");
                        }
                    }
                    _ => return unsupported(format!("{name}()")),
                }
            }
            [tag, _, name, args] if atom(tag) == Some("user_type") => {
                if let (Some(name), Some(args)) = (atom(name), list(args)) {
                    if args.is_empty()
                        && let Some((&alias, &body)) = self.aliases.get_key_value(name)
                    {
                        if self.recursive.contains(alias) || !self.active.insert(alias) {
                            self.recursive.extend(self.active.iter().copied());
                            return unsupported(format!("recursive type {alias}/0"));
                        }
                        let resolved = self.translate(body, depth + 1);
                        self.active.remove(alias);
                        return resolved;
                    }
                    return unsupported(format!("{name}/{}", args.len()));
                }
                return unsupported("typespec expression");
            }
            [tag, _, items] if atom(tag) == Some("remote_type") => {
                if let Some([module, name, args]) = list(items)
                    && let (Some(module), Some(name), Some(args)) =
                        (atom_literal(module), atom_literal(name), list(args))
                {
                    if module == "Elixir.String" && name == "t" && args.is_empty() {
                        return Ok(SpecType::Binary);
                    }
                    return unsupported(format!("{}.{name}/{}", module_name(module), args.len()));
                }
                return unsupported("typespec expression");
            }
            [tag, _, Term::Integer(integer)] if atom(tag) == Some("integer") => {
                return unsupported(match integer {
                    Integer::Small(n) => n.to_string(),
                    Integer::Big {
                        negative,
                        magnitude,
                    } => Big::from_le_bytes(*negative, magnitude).to_decimal(),
                });
            }
            _ => match atom_literal(term) {
                Some(name) => SpecType::LiteralAtom {
                    name: name.to_owned(),
                },
                None => return unsupported("typespec expression"),
            },
        })
    }
}

// Library, standalone and project modules are lowered before the target is
// selected. Keep an unsupported contract local to its function on native.
pub(super) fn native(functions: &mut [crate::wire::Function]) {
    fn unavailable(ty: &SpecType) -> Option<&SpecType> {
        match ty {
            SpecType::Pid | SpecType::Reference => Some(ty),
            SpecType::Tuple { fields } | SpecType::Union { members: fields } => {
                fields.iter().find_map(unavailable)
            }
            SpecType::Map { key, value } => unavailable(key).or_else(|| unavailable(value)),
            SpecType::List { element } => unavailable(element),
            SpecType::Any
            | SpecType::Atom
            | SpecType::LiteralAtom { .. }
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
            | SpecType::Unsupported { .. } => None,
        }
    }
    for function in functions {
        for spec in &mut function.specs {
            if let Spec::Signature {
                arguments, result, ..
            } = spec
            {
                for root in arguments.iter_mut().chain([result]) {
                    if let Some(ty) = unavailable(root) {
                        *root = SpecType::Unsupported {
                            description: ty.to_string(),
                        }
                        .into();
                    }
                }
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
