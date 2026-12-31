//! The program's own inspectors in error messages.
//!
//! A message is often formatted where no actor is at hand. The analysis
//! admits only inspectors whose functions never use one, so a message calls
//! copies of these functions that take none.
use super::{Mapping, Representation, case, expression, moves};
use crate::analysis::{ExprKind, FunctionId, FunctionTail, Program, TypedExpr};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// The name prefix of the copies, before the index of the function.
pub(super) const FUNCTION_PREFIX: &str = "exn_message";

#[derive(Default)]
pub(super) struct Inspectors {
    /// The declaration for each struct layout, and the functions it calls.
    texts: BTreeMap<usize, (String, BTreeSet<usize>)>,
    functions: BTreeMap<usize, String>,
}

impl Inspectors {
    pub(super) fn collect(
        program: &Program,
        indices: &BTreeMap<&FunctionId, usize>,
        representation: Representation<'_>,
        runtime_errors: bool,
    ) -> Self {
        let representation = Representation {
            in_message: true,
            actor_context: false,
            track_function: false,
            record_calls: false,
            warning_callers: None,
            paths: None,
            ..representation
        };
        let error = if runtime_errors {
            "RuntimeError"
        } else {
            "std::io::Error"
        };
        let render = |body: &TypedExpr| {
            let mut rust = String::new();
            let mut mappings = Vec::<Mapping<'_>>::new();
            expression(body, indices, &mut rust, 0, &mut mappings, representation);
            case::without_braces(body, &mut rust, 0);
            rust
        };
        let mut found = Self::default();
        for (&id, text) in &program.message_inspections {
            let mut called = BTreeSet::new();
            calls(text, program, &mut called);
            let functions = called.iter().map(|target| indices[target]).collect();
            for target in called {
                found.functions.entry(indices[target]).or_insert_with(|| {
                    let function = &program.functions[target];
                    assert!(
                        matches!(function.tail, FunctionTail::Ordinary),
                        "an inspector in a message does not recur"
                    );
                    let _moves = moves::FunctionScope::enter(
                        representation.shapes,
                        &function.body,
                        &function.params,
                    );
                    let parameters: Vec<_> = function
                        .params
                        .iter()
                        .map(|(version, ty)| {
                            let ty = representation.rust_type(*ty);
                            if moves::is_unread_parameter(*version) {
                                return format!("_: {ty}");
                            }
                            let mutable = if moves::is_changed(*version) {
                                "mut "
                            } else {
                                ""
                            };
                            format!("{mutable}v{version}: {ty}")
                        })
                        .collect();
                    format!(
                        "fn {FUNCTION_PREFIX}_{}({}) -> Result<{}, {error}> {{\n    Ok({})\n}}\n",
                        indices[target],
                        parameters.join(", "),
                        representation.rust_type(function.body.ty),
                        render(&function.body)
                    )
                });
            }
            let ty = representation.rust_type(representation.shapes.witness(id));
            let declaration = format!(
                "fn inspect_own_{id}(value: &{ty}) -> String {{\n    let text = (|| -> Result<Binary, {error}> {{ Ok({}) }})();\n    own_text(text.expect(\"verified inspection document\").as_bytes())\n}}\n",
                render(text)
            );
            found.texts.insert(id, (declaration, functions));
        }
        found
    }

    /// What the message of a struct with the layout `id` needs, without the
    /// functions that `emitted` has already.
    pub(super) fn declaration(&self, id: usize, emitted: &mut BTreeSet<usize>) -> String {
        let mut rust = String::new();
        if let Some((text, functions)) = self.texts.get(&id) {
            rust.push_str(text);
            for &index in functions {
                if emitted.insert(index) {
                    write!(rust, "{}", self.functions[&index]).unwrap();
                }
            }
        }
        rust
    }
}

fn calls<'a>(body: &'a TypedExpr, program: &'a Program, called: &mut BTreeSet<&'a FunctionId>) {
    body.walk(&mut |expression| {
        if let ExprKind::Call(target, _) = &expression.kind
            && called.insert(target)
        {
            calls(&program.functions[target].body, program, called);
        }
    });
}
