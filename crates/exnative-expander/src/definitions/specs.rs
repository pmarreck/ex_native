//! Function and type specifications in debug information. The forms here
//! follow the Erlang abstract type format as recorded by the expansion oracle.

mod types;

use std::collections::{BTreeMap, BTreeSet};

use exnative_syntax::term::Term;

use super::payload::annotation;
use crate::functions::Definition;
use crate::meta::{atom, line, list, triple};
use crate::state::Env;
use crate::{Expanded, unsupported};
use types::{TypeContext, atom_node, ty, type_form, types};

#[derive(Default)]
pub(super) struct Specs {
    callbacks: BTreeMap<(String, usize), Signature>,
    optional: BTreeSet<(String, usize)>,
    entries: BTreeMap<(String, usize), Signature>,
    types: Vec<TypeDeclaration>,
    opaque: Vec<TypeDeclaration>,
    private: Vec<TypeDeclaration>,
    declared_types: BTreeSet<(String, usize)>,
    pending_bare: Vec<String>,
}

struct TypeDeclaration {
    line: i64,
    name: String,
    params: Vec<Term>,
    body: Term,
}

enum Alternative {
    Generated(Term),
    Source {
        position: Term,
        args: Vec<Term>,
        result: Term,
        constraints: Vec<Term>,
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
                constraints,
            } => {
                if macro_callback {
                    args.insert(0, ty(position.clone(), "term", vec![]));
                }
                let input = ty(position.clone(), "product", args);
                let fun = ty(position.clone(), "fun", vec![input, result]);
                if constraints.is_empty() {
                    fun
                } else {
                    ty(position, "bounded_fun", vec![fun, Term::list(constraints)])
                }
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
        match kind {
            "type" | "typep" | "opaque" => return self.add_type(kind, spec, e),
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
            "spec" | "callback" | "macrocallback" => {}
            _ => return unsupported("unknown typespec attribute"),
        }
        let (spec_body, guard_terms) = match triple(spec) {
            Some((Term::Atom(op), _, parts)) if op == "when" => {
                let Some([body, guards]) = list(parts) else {
                    return unsupported("a spec with an invalid when clause");
                };
                let Some(guards) = list(guards) else {
                    return unsupported("a spec with non-keyword when constraints");
                };
                (body, guards)
            }
            _ => (spec, &[][..]),
        };
        let Some((Term::Atom(op), _, terms)) = triple(spec_body) else {
            return unsupported("a spec without a return type");
        };
        let Some([head, result]) = list(terms).filter(|_| op == "::") else {
            return unsupported("a spec with constraints or an invalid head");
        };
        let Some((Term::Atom(name), meta, args_term)) = triple(head) else {
            return unsupported("a spec without a named function");
        };
        let raw_args = match args_term {
            Term::Atom(_) => &[][..],
            _ => match list(args_term) {
                Some(args) => args,
                None => return unsupported("a spec without an argument list"),
            },
        };
        let mut vars = BTreeSet::new();
        for guard in guard_terms {
            let Term::Tuple(pair) = guard else {
                return unsupported("a spec with a non-keyword when constraint");
            };
            let [Term::Atom(var), _] = pair.as_slice() else {
                return unsupported("a spec with a non-atom when constraint key");
            };
            vars.insert(var.clone());
        }
        let mut ctx = TypeContext {
            env: e,
            vars,
            allow_pending_bare: true,
            pending_bare: &mut self.pending_bare,
        };
        let position = annotation(meta);
        let args = types(raw_args, &mut ctx)?;
        let result = type_form(result, &mut ctx)?;
        let mut constraints = Vec::new();
        for guard in guard_terms {
            let Term::Tuple(pair) = guard else { continue };
            let [Term::Atom(var), bound] = pair.as_slice() else {
                continue;
            };
            if triple(bound)
                .is_some_and(|(h, _, t)| atom(h) == Some("var") && matches!(t, Term::Atom(_)))
            {
                continue;
            }
            let var_node = Term::tuple(vec![Term::atom("var"), position.clone(), Term::atom(var)]);
            let bound = type_form(bound, &mut ctx)?;
            constraints.push(ty(
                position.clone(),
                "constraint",
                vec![
                    atom_node(position.clone(), "is_subtype"),
                    Term::list(vec![var_node, bound]),
                ],
            ));
        }
        let entries = match kind {
            "spec" => &mut self.entries,
            _ => &mut self.callbacks,
        };
        let target = entries
            .entry((name.clone(), args.len()))
            .or_insert_with(|| Signature {
                line: line(meta),
                macro_callback: false,
                alternatives: Vec::new(),
            });
        target.macro_callback |= kind == "macrocallback";
        target.alternatives.push(Alternative::Source {
            position,
            args,
            result,
            constraints,
        });
        Ok(())
    }

    fn add_type(&mut self, kind: &str, spec: &Term, e: &Env) -> Expanded<()> {
        let Some((Term::Atom(op), _, terms)) = triple(spec) else {
            return unsupported("a type declaration without ::");
        };
        let Some([head, body]) = list(terms).filter(|_| op == "::") else {
            return unsupported("a type declaration without ::");
        };
        let Some((Term::Atom(name), meta, params_term)) = triple(head) else {
            return unsupported("a type declaration without a name");
        };
        let raw_params = match params_term {
            Term::Atom(_) => &[][..],
            _ => match list(params_term) {
                Some(params) => params,
                None => return unsupported("a type declaration with invalid parameters"),
            },
        };
        let mut vars = BTreeSet::new();
        let mut params = Vec::with_capacity(raw_params.len());
        for param in raw_params {
            let Some((Term::Atom(var), var_meta, Term::Atom(_))) = triple(param) else {
                return unsupported("a type parameter that is not a variable");
            };
            vars.insert(var.clone());
            params.push(Term::tuple(vec![
                Term::atom("var"),
                annotation(var_meta),
                Term::atom(var),
            ]));
        }
        self.declared_types.insert((name.clone(), params.len()));
        let mut ctx = TypeContext {
            env: e,
            vars,
            allow_pending_bare: true,
            pending_bare: &mut self.pending_bare,
        };
        let body = type_form(body, &mut ctx)?;
        let group = match kind {
            "type" => &mut self.types,
            "typep" => &mut self.private,
            "opaque" => &mut self.opaque,
            _ => return unsupported(format!("a type declaration of kind {kind}")),
        };
        group.push(TypeDeclaration {
            line: line(meta),
            name: name.clone(),
            params,
            body,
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
        for bare in &self.pending_bare {
            if !self.declared_types.contains(&(bare.clone(), 0)) {
                return unsupported(format!("type {bare} in a specification"));
            }
        }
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
        for (key, mut signature) in self.entries.into_iter().rev() {
            let Some(def) = definitions.get(&key) else {
                return unsupported("a specification for an undefined function");
            };
            if unreachable.contains(&key) {
                continue;
            }
            let key = if matches!(def.kind.as_str(), "defmacro" | "defmacrop") {
                signature.macro_callback = true;
                (format!("MACRO-{}", key.0), key.1 + 1)
            } else {
                key
            };
            specs.push(signature.attribute("spec", &key));
        }
        // Elixir emits each group in reverse declaration order after
        // signatures. A private type has the same abstract form as a
        // public type, with no preceding export.
        for (group, kind, public) in [
            (self.private, "type", false),
            (self.opaque, "opaque", true),
            (self.types, "type", true),
        ] {
            for decl in group.into_iter().rev() {
                let attribute = |tag, value| {
                    Term::tuple(vec![
                        Term::atom("attribute"),
                        Term::int(decl.line),
                        Term::atom(tag),
                        value,
                    ])
                };
                let name = Term::atom(&decl.name);
                if public {
                    let key = Term::tuple(vec![name.clone(), Term::int(decl.params.len() as i64)]);
                    specs.push(attribute("export_type", Term::list(vec![key])));
                }
                specs.push(attribute(
                    kind,
                    Term::tuple(vec![name, decl.body, Term::list(decl.params)]),
                ));
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definitions::{Expansion, expand_file};
    use exnative_syntax::parse::{Options, string_to_quoted};

    #[test]
    fn bare_builtin_types_keep_their_annotation() {
        let env = Env::new("test.ex");
        let meta = Term::keywords(vec![("line", Term::int(3)), ("column", Term::int(12))]);
        let bare = |name: &str| Term::call(Term::atom(name), meta.clone(), Term::atom("nil"));
        let pos = Term::tuple(vec![Term::int(3), Term::int(12)]);
        let mut pending = Vec::new();
        let mut ctx = TypeContext {
            env: &env,
            vars: BTreeSet::new(),
            allow_pending_bare: false,
            pending_bare: &mut pending,
        };
        for name in ["integer", "pos_integer", "non_neg_integer"] {
            assert_eq!(
                type_form(&bare(name), &mut ctx).unwrap(),
                ty(pos.clone(), name, vec![])
            );
        }
        assert!(type_form(&bare("not_a_builtin"), &mut ctx).is_err());
    }

    #[test]
    fn module_typespecs_support_types_when_functions_structs_and_reject_unknown_bare() {
        let source = r#"
defmodule SpecRich do
  @typedoc "A rich type"
  @typedoc since: "1.0.0"
  @type t :: %__MODULE__{id: pos_integer(), mode: :fast | :slow}
  @typep pair(a) :: {a, [binary(), ...]}
  @opaque handle :: (t, keyword(any()) -> {:ok, iodata()} | {:error, 1..10})
  @dialyzer {:nowarn_function, build: 1}
  @deprecated "Use build/2 instead"
  @doc since: "1.0.0"
  defstruct [:id, :mode]

  @spec build(x) :: {:ok, pair(x)} | <<_::8, _::_*8>> when x: var
  def build(x), do: {:ok, {x, ["a"]}}
end
"#;
        let forms = string_to_quoted(source, "spec_rich.ex", Options::default()).unwrap();
        let Expansion::Modules { modules, .. } = expand_file(&forms, "spec_rich.ex").unwrap()
        else {
            panic!("expected expanded modules");
        };
        assert_eq!(modules.len(), 1);
        assert!(modules[0].payload.is_ok(), "{:?}", modules[0].payload);

        let bad = r#"
defmodule SpecBad do
  @spec f(unknown_bare_type) :: :ok
  def f(x), do: x
end
"#;
        let forms = string_to_quoted(bad, "spec_bad.ex", Options::default()).unwrap();
        let Expansion::Modules { modules, .. } = expand_file(&forms, "spec_bad.ex").unwrap() else {
            panic!("expected expanded modules");
        };
        assert!(modules[0].payload.is_err());
    }
}

#[cfg(test)]
mod declaration_tests;
