//! Function specifications in debug information. The forms here follow
//! the Erlang abstract type format as recorded by the expansion oracle.

use std::collections::{BTreeMap, BTreeSet};

use exnative_syntax::term::Term;

use super::payload::annotation;
use crate::functions::Definition;
use crate::meta::{line, list, triple};
use crate::state::Env;
use crate::{Expanded, unsupported};

#[derive(Default)]
pub(super) struct Specs {
    callbacks: BTreeMap<(String, usize), Signature>,
    optional: BTreeSet<(String, usize)>,
    entries: BTreeMap<(String, usize), Signature>,
}

enum Alternative {
    Generated(Term),
    Source {
        position: Term,
        args: Vec<Term>,
        result: Term,
    },
}

impl Alternative {
    fn form(self, macro_callback: bool) -> Term {
        match self {
            Self::Generated(term) => term,
            Self::Source {
                position,
                mut args,
                result,
            } => {
                if macro_callback {
                    args.insert(0, ty(position.clone(), "term", vec![]));
                }
                let input = ty(position.clone(), "product", args);
                ty(position, "fun", vec![input, result])
            }
        }
    }
}
struct Signature {
    line: i64,
    macro_callback: bool,
    alternatives: Vec<Alternative>,
}

impl Specs {
    pub(super) fn add_implementation(
        &mut self,
        meta: &Term,
        implementation: &super::Implementation,
    ) -> Expanded<()> {
        let key = ("__impl__".to_owned(), 1);
        if self.entries.contains_key(&key) {
            return unsupported("an explicit specification for __impl__/1");
        }
        self.entries.insert(
            key,
            Signature {
                line: line(meta),
                macro_callback: false,
                alternatives: implementation
                    .signatures(meta)
                    .into_iter()
                    .map(Alternative::Generated)
                    .collect(),
            },
        );
        Ok(())
    }

    pub(super) fn defines_behaviour(&self) -> bool {
        !self.callbacks.is_empty()
    }

    pub(super) fn add(&mut self, kind: &str, spec: &Term, e: &Env) -> Expanded<()> {
        let entries = match kind {
            "spec" => &mut self.entries,
            "callback" | "macrocallback" => &mut self.callbacks,
            "optional_callbacks" => {
                let Some(keys) = crate::imports::keyword_list(spec) else {
                    return unsupported("computed optional callback keys");
                };
                for key in keys {
                    if !self.optional.insert(key) {
                        return unsupported("duplicate optional callback");
                    }
                }
                return Ok(());
            }
            _ => return unsupported("unknown typespec attribute"),
        };
        let Some((Term::Atom(op), _, terms)) = triple(spec) else {
            return unsupported("a spec without a return type");
        };
        let Some([head, result]) = list(terms).filter(|_| op == "::") else {
            return unsupported("a spec with constraints or an invalid head");
        };
        let Some((Term::Atom(name), meta, args)) = triple(head) else {
            return unsupported("a spec without a named function");
        };
        let Some(args) = list(args) else {
            return unsupported("a spec without an argument list");
        };
        let args = types(args, e)?;
        let target = entries
            .entry((name.clone(), args.len()))
            .or_insert_with(|| Signature {
                line: line(meta),
                macro_callback: false,
                alternatives: Vec::new(),
            });
        target.macro_callback |= kind == "macrocallback";
        target.alternatives.push(Alternative::Source {
            position: annotation(meta)?,
            args,
            result: type_form(result, e)?,
        });
        Ok(())
    }

    /// Group alternatives in source order. Specifications of unreachable
    /// private functions are omitted along with their code.
    pub(super) fn finish(
        mut self,
        definitions: &BTreeMap<(String, usize), Definition>,
        unreachable: &[(String, usize)],
    ) -> Expanded<Term> {
        let mut specs = Vec::new();
        // Erlang groups alternatives by key. An optional flag is a
        // separate attribute at the first signature's source line.
        for (key, signature) in self.callbacks.into_iter().rev() {
            let optional = self.optional.remove(&key);
            // Group and order by the source signature before exposing the
            // extra caller argument in Erlang callback metadata.
            let key = if signature.macro_callback {
                (format!("MACRO-{}", key.0), key.1 + 1)
            } else {
                key
            };
            let line = signature.line;
            specs.push(signature.attribute("callback", &key));
            if optional {
                specs.push(Term::tuple(vec![
                    Term::atom("attribute"),
                    Term::int(line),
                    Term::atom("optional_callbacks"),
                    Term::list(vec![signature_key(&key)]),
                ]));
            }
        }
        if !self.optional.is_empty() {
            return unsupported("an optional callback without a signature");
        }
        for (key, signature) in self.entries.into_iter().rev() {
            let Some(def) = definitions.get(&key) else {
                return unsupported("a specification for an undefined function");
            };
            if !matches!(def.kind.as_str(), "def" | "defp") {
                return unsupported("a specification for a macro");
            }
            if unreachable.contains(&key) {
                continue;
            }
            specs.push(signature.attribute("spec", &key));
        }
        Ok(Term::list(specs))
    }
}

fn signature_key(key: &(String, usize)) -> Term {
    Term::tuple(vec![Term::atom(&key.0), Term::int(key.1 as i64)])
}

impl Signature {
    fn attribute(self, kind: &str, key: &(String, usize)) -> Term {
        Term::tuple(vec![
            Term::atom("attribute"),
            Term::int(self.line),
            Term::atom(kind),
            Term::tuple(vec![
                signature_key(key),
                Term::list(
                    self.alternatives
                        .into_iter()
                        .map(|alt| alt.form(self.macro_callback))
                        .collect(),
                ),
            ]),
        ])
    }
}

fn ty(position: Term, name: &str, args: Vec<Term>) -> Term {
    Term::tuple(vec![
        Term::atom("type"),
        position,
        Term::atom(name),
        Term::list(args),
    ])
}

fn types(items: &[Term], e: &Env) -> Expanded<Vec<Term>> {
    items.iter().map(|arg| type_form(arg, e)).collect()
}

fn type_form(form: &Term, e: &Env) -> Expanded<Term> {
    // Neither [t] nor the literal pair {s, t} carries a source position.
    if let Some([item]) = list(form) {
        return Ok(ty(Term::int(0), "list", vec![type_form(item, e)?]));
    }
    if let Term::Tuple(parts) = form
        && parts.len() == 2
    {
        return Ok(ty(Term::int(0), "tuple", types(parts, e)?));
    }
    let Some((callee, meta, terms)) = triple(form) else {
        return unsupported("a type outside the supported built-in types");
    };
    let pos = annotation(meta)?;
    // A bare name such as integer has a variable context in quoted
    // syntax. Only the zero-argument built-ins below can accept it.
    let args = match (callee, terms) {
        (Term::Atom(_), Term::Atom(_)) => &[][..],
        _ => match list(terms) {
            Some(items) => items,
            None => return unsupported("a type without an argument list"),
        },
    };
    if let Some((Term::Atom(dot), dot_meta, parts)) = triple(callee)
        && dot == "."
        && let Some([target, name @ Term::Atom(_)]) = list(parts)
    {
        let module = super::module_name(target, e)?;
        crate::lexical::alias_reference(&module, e);
        let atom = |value| Term::tuple(vec![Term::atom("atom"), Term::int(0), value]);
        return Ok(Term::tuple(vec![
            Term::atom("remote_type"),
            annotation(dot_meta)?,
            Term::list(vec![
                atom(Term::atom(&module)),
                atom(name.clone()),
                Term::list(types(args, e)?),
            ]),
        ]));
    }
    let Term::Atom(name) = callee else {
        return unsupported("a dynamic type");
    };
    match (name.as_str(), args) {
        (
            "atom" | "binary" | "float" | "integer" | "number" | "pid" | "reference"
            | "non_neg_integer" | "pos_integer" | "neg_integer" | "term",
            [],
        ) => Ok(ty(pos, name, vec![])),
        ("list", [item]) => Ok(ty(pos, "list", vec![type_form(item, e)?])),
        ("{}", items) => Ok(ty(pos, "tuple", types(items, e)?)),
        ("map" | "tuple", []) => Ok(Term::tuple(vec![
            Term::atom("type"),
            pos,
            Term::atom(name),
            Term::atom("any"),
        ])),
        ("%{}", items) => {
            let fields = items
                .iter()
                .map(|item| map_field(item, e))
                .collect::<Expanded<_>>()?;
            Ok(ty(pos, "map", fields))
        }
        ("|", [left, right]) => {
            let mut members = Vec::new();
            union_members(left, &mut members, e)?;
            union_members(right, &mut members, e)?;
            Ok(ty(pos, "union", members))
        }
        ("::", [var, ty]) => {
            let Some((name @ Term::Atom(_), meta, Term::Atom(_))) = triple(var) else {
                return unsupported("a type annotation without a variable");
            };
            let var = Term::tuple(vec![Term::atom("var"), annotation(meta)?, name.clone()]);
            Ok(Term::tuple(vec![
                Term::atom("ann_type"),
                pos,
                Term::list(vec![var, type_form(ty, e)?]),
            ]))
        }
        _ => unsupported(format!("type {name} in a specification")),
    }
}

fn map_field(form: &Term, e: &Env) -> Expanded<Term> {
    if let Term::Tuple(pair) = form
        && let [key, value] = pair.as_slice()
        && let Some((Term::Atom(mode), meta, terms)) = triple(key)
        && let Some([key]) = list(terms)
    {
        let field = match mode.as_str() {
            "optional" => "map_field_assoc",
            "required" => "map_field_exact",
            _ => return unsupported("a map type key without required or optional"),
        };
        return Ok(ty(
            annotation(meta)?,
            field,
            vec![type_form(key, e)?, type_form(value, e)?],
        ));
    }
    unsupported("a map type field without required or optional")
}

fn union_members(form: &Term, members: &mut Vec<Term>, e: &Env) -> Expanded<()> {
    if let Some((Term::Atom(name), _, parts)) = triple(form)
        && name == "|"
        && let Some([left, right]) = list(parts)
    {
        union_members(left, members, e)?;
        union_members(right, members, e)?;
    } else {
        members.push(type_form(form, e)?);
    }
    Ok(())
}

#[test]
fn bare_builtin_types_keep_their_annotation() {
    let env = Env::new("test.ex");
    let meta = Term::keywords(vec![("line", Term::int(3)), ("column", Term::int(12))]);
    let bare = |name: &str| Term::call(Term::atom(name), meta.clone(), Term::atom("nil"));
    let pos = Term::tuple(vec![Term::int(3), Term::int(12)]);
    for name in ["integer", "pos_integer", "non_neg_integer"] {
        assert_eq!(
            type_form(&bare(name), &env).unwrap(),
            ty(pos.clone(), name, vec![])
        );
    }
    assert!(type_form(&bare("not_a_builtin"), &env).is_err());
}
