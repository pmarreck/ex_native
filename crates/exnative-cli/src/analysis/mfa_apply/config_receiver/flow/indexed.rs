//! Resolve the argument flow of Enum.at and Enum.fetch!. Use only
//! lowered helper identities, never the name of an application method.
use super::{ExprKind, FunctionId, Sources, Trace, TypedExpr};
use std::collections::BTreeSet;

const INDEXING: &str = "ExNative.Native.EnumIndexing";

pub(super) fn selector(id: &FunctionId) -> bool {
    id.module == INDEXING
}

#[derive(Clone, Copy)]
enum Argument<'a> {
    Input(usize),
    Constant(&'a TypedExpr),
    Other,
}

impl<'a> Argument<'a> {
    fn value(self, inputs: &'a [TypedExpr]) -> Option<&'a TypedExpr> {
        match self {
            Self::Input(i) => inputs.get(i),
            Self::Constant(value) => Some(value),
            Self::Other => None,
        }
    }
}

fn indexed_item(items: &[TypedExpr], i: i64) -> Option<&TypedExpr> {
    let distance = usize::try_from(i.unsigned_abs()).ok()?;
    items.get(if i < 0 {
        items.len().checked_sub(distance)?
    } else {
        distance
    })
}

impl<'a> Trace<'a, '_> {
    // Carry argument identities through forwarding functions, including
    // the lower arities generated for defaults. A cycle has no known
    // selector. Locals in one function never bind in another.
    fn forwarded(&self, mut id: &'a FunctionId, count: usize) -> Option<(bool, Vec<Argument<'a>>)> {
        let mut arguments: Vec<_> = (0..count).map(Argument::Input).collect();
        let mut seen = BTreeSet::new();
        loop {
            let target = self.functions.get(id)?;
            if selector(id) {
                if !target.native_helper {
                    return None;
                }
                return match (target.origin.name.as_str(), arguments.len()) {
                    ("at", 2 | 3) => Some((true, arguments)),
                    ("fetch!", 2) => Some((false, arguments)),
                    _ => None,
                };
            }
            let (ExprKind::Call(inner, operands)
            | ExprKind::TailCall {
                target: inner,
                args: operands,
                ..
            }) = &target.body.kind
            else {
                return None;
            };
            if !seen.insert(id) {
                return None;
            }
            arguments = operands
                .iter()
                .map(|operand| match operand.kind {
                    ExprKind::Integer(_) | ExprKind::Atom(_) => Argument::Constant(operand),
                    ExprKind::Variable(version) => target
                        .params
                        .iter()
                        .position(|(v, _)| *v == version)
                        .and_then(|i| arguments.get(i).copied())
                        .unwrap_or(Argument::Other),
                    _ => Argument::Other,
                })
                .collect();
            id = inner;
        }
    }

    // A wider list element type can include a computed atom from a
    // different row. Refine only a direct success binding and only when
    // every branch supplies a complete list and a known position.
    pub(super) fn fetched_binding(
        &mut self,
        value: &'a TypedExpr,
        inputs: &'a [TypedExpr],
    ) -> Option<()> {
        use super::MatchStep;
        if self.writes.is_none() || !value.ty.is_atom() {
            return None;
        }
        let ExprKind::CaseValue { subject, steps } = &value.kind else {
            return None;
        };
        let (MatchStep::Field(1), prefix) = steps.split_last()? else {
            return None;
        };
        if !prefix.iter().all(|step| {
            matches!(
                step,
                MatchStep::Variant(_) | MatchStep::Variants(_) | MatchStep::TupleFields(_)
            )
        }) {
            return None;
        }
        let ExprKind::ListSequence {
            operation: crate::analysis::ListOperation::Fetch,
            list,
            index: Some(index),
            ..
        } = &inputs.get(*subject)?.kind
        else {
            return None;
        };
        let indices = self.alternatives(index)?;
        let mut choices = Vec::new();
        for input in self.alternatives(list)? {
            let ExprKind::List { items, tail: None } = &input.kind else {
                return None;
            };
            for index in &indices {
                let ExprKind::Integer(i) = index.kind else {
                    return None;
                };
                let Some(item) = indexed_item(items, i) else {
                    continue;
                };
                if !item.ty.is_atom() {
                    return None;
                }
                choices.push(item.ty);
            }
        }
        if !choices.is_empty() {
            self.endpoints
                .insert(std::ptr::from_ref(value), choices.into());
        }
        Some(())
    }

    pub(super) fn list_result(
        &self,
        operation: &crate::analysis::ListOperation,
        roots: Sources,
        index: Option<&'a TypedExpr>,
        hit: Option<crate::analysis::Type>,
    ) -> Sources {
        use super::super::sources::projection::Pick;
        use super::Source;
        use crate::analysis::ListOperation;
        match operation {
            ListOperation::Take => self.sliced(&roots, index.expect("take count"), true),
            ListOperation::ToList => roots,
            ListOperation::Reverse => Source::reverse(roots, self.paths),
            ListOperation::DropExact(n) => {
                Source::tail(roots, usize::try_from(*n).unwrap_or(usize::MAX), self.paths)
            }
            ListOperation::Fetch => {
                // Only a successful fetch exposes the module in field 1.
                let Some(hit) = hit else {
                    return Sources::new();
                };
                let selected = self.fetch_items(&roots, index.expect("fetch index"));
                super::super::sources::tuple_field(1, Some(hit.canonical_key()), selected)
            }
            ListOperation::Sort => Source::sorted(roots, self.paths),
            ListOperation::Uniq => Source::unique(roots, self.paths),
            ListOperation::Min => {
                Source::selected_items(&roots, Default::default(), Pick::Minimum, self.paths)
            }
            ListOperation::Max => {
                Source::selected_items(&roots, Default::default(), Pick::Maximum, self.paths)
            }
            ListOperation::Count | ListOperation::Sum => Sources::from([Source::Unknown]),
        }
    }

    pub(super) fn sliced(&self, roots: &Sources, index: &'a TypedExpr, take: bool) -> Sources {
        let counts = self.alternatives(index).and_then(|choices| {
            choices
                .into_iter()
                .map(|item| {
                    if let ExprKind::Integer(i) = item.kind {
                        Some(i)
                    } else {
                        None
                    }
                })
                .collect()
        });
        super::Source::slice(roots, take, counts, self.paths)
    }

    // Enum.fetch/2 is lowered directly, unlike the Enum.at/3 helper.
    // Both inputs have already been visited, including any writes.
    pub(super) fn fetch_items(&self, roots: &Sources, index: &'a TypedExpr) -> Sources {
        use super::super::sources::projection::Pick;
        use super::Source;
        let all = || Source::project_item(roots, 0, None, self.paths);
        let Some(positions) = self.alternatives(index) else {
            return all();
        };
        let mut result = Sources::new();
        for position in positions {
            let ExprKind::Integer(i) = position.kind else {
                return all();
            };
            let Ok(distance) = usize::try_from(i.unsigned_abs()) else {
                continue;
            };
            let (skip, pick) = if i < 0 {
                (0, Pick::FromEnd(distance))
            } else {
                (distance, Pick::First)
            };
            result.extend(Source::selected_items(
                roots,
                super::super::sources::projection::View::skip(skip),
                pick,
                self.paths,
            ));
        }
        result
    }

    // The ordinary call trace retains all effects, including eager
    // fallback evaluation. Refine only the returned module origins.
    pub(super) fn indexed(
        &mut self,
        id: &'a FunctionId,
        inputs: &'a [TypedExpr],
        args: &[Sources],
        expr: &TypedExpr,
        ordinary: &Sources,
    ) -> Option<Sources> {
        use super::Source;
        let possible_list = |source: &Source| {
            matches!(
                source,
                Source::Cell(_, None, ..)
                    | Source::Parameter(..)
                    | Source::Window(..)
                    | Source::Values(Some(_), _)
            )
        };
        if self.list_atoms.is_none() && !args.iter().flatten().any(possible_list) {
            return None;
        }
        let (at, operands) = self.forwarded(id, inputs.len())?;
        if self.writes.is_some()
            && let Some(values) = self.literal_index(at, &operands, inputs, args, expr)
        {
            return Some(values);
        }
        let Argument::Input(slot) = operands[0] else {
            return None;
        };
        let roots = args.get(slot)?;
        if !roots.iter().any(possible_list) {
            return None;
        }
        let index = operands[1].value(inputs)?;
        let mut selected = self.fetch_items(roots, index);
        // All arguments have already been visited. An explicit default
        // can run side effects even when no receiver comes from its value.
        if at
            && let Some(default) = operands.get(2)
            && !self.in_range(roots, index)
        {
            match *default {
                Argument::Input(i) => selected.extend(args.get(i)?.iter().cloned()),
                Argument::Constant(value) => {
                    let ExprKind::Atom(name) = &value.kind else {
                        return None;
                    };
                    selected.insert(self.stored_atom(value, name.clone()));
                }
                Argument::Other => selected.extend(ordinary.iter().cloned()),
            }
        }
        Some(selected)
    }

    fn in_range(&self, roots: &Sources, index: &'a TypedExpr) -> bool {
        let Some(choices) = self.alternatives(index) else {
            return false;
        };
        !choices.is_empty()
            && !roots.is_empty()
            && roots.iter().all(|root| {
                let Some(len) = root.fixed_list_len(self.paths) else {
                    return false;
                };
                choices.iter().all(|choice| match choice.kind {
                    ExprKind::Integer(n) if n < 0 => n.unsigned_abs() <= len as u64,
                    ExprKind::Integer(n) => n.unsigned_abs() < len as u64,
                    _ => false,
                })
            })
    }

    fn literal_index(
        &mut self,
        at: bool,
        operands: &[Argument<'a>],
        inputs: &'a [TypedExpr],
        args: &[Sources],
        expr: &TypedExpr,
    ) -> Option<Sources> {
        let atoms = self.list_atoms.as_ref()?;
        let list = operands[0].value(inputs)?;
        let position = operands[1].value(inputs)?;
        let mut selected = Vec::new();
        let mut needs_default = false;
        let list = self.literal(list).unwrap_or(list);
        let position = self.literal(position).unwrap_or(position);
        let pairs = matching_arms(list, position).unwrap_or_else(|| vec![(list, position)]);
        for (list, position) in pairs {
            let indices = self.alternatives(position)?;
            for result in self.alternatives(list)? {
                let ExprKind::List { items, tail: None } = &result.kind else {
                    return None;
                };
                for index in &indices {
                    let ExprKind::Integer(i) = index.kind else {
                        // An arbitrary index can return any element. A
                        // fetch! outside the list raises before the write.
                        if !index.ty.is_integer() {
                            return None;
                        }
                        selected.extend(items);
                        needs_default |= at;
                        break;
                    };
                    if let Some(item) = indexed_item(items, i) {
                        selected.push(item);
                    } else {
                        needs_default |= at;
                    }
                }
            }
        }
        let mut values = Sources::new();
        let mut types = Vec::new();
        for item in selected {
            let origins = atoms.get(&std::ptr::from_ref(item))?;
            types.push(item.ty);
            values.extend(origins.iter().cloned());
        }
        if needs_default {
            // An implicit nil is not a known module. Leave that result
            // to the ordinary write diagnostic.
            let fallback = *operands.get(2)?;
            let value = fallback.value(inputs)?;
            if !value.ty.is_atom() {
                return None;
            }
            types.push(value.ty);
            match fallback {
                Argument::Input(i) => values.extend(args.get(i)?.iter().cloned()),
                Argument::Constant(expr) => {
                    let ExprKind::Atom(name) = &expr.kind else {
                        return None;
                    };
                    values.insert(self.stored_atom(expr, name.clone()));
                }
                Argument::Other => return None,
            }
        }
        if types.is_empty() {
            return None;
        }
        self.endpoints
            .insert(std::ptr::from_ref(expr), types.into());
        Some(values)
    }
}

// A case on the very same bound value with the same ordered literal
// patterns makes the same choice twice. Never infer this from two
// evaluations of a call, or from a guard that might observe state.
fn matching_arms<'a>(
    left: &'a TypedExpr,
    right: &'a TypedExpr,
) -> Option<Vec<(&'a TypedExpr, &'a TypedExpr)>> {
    use super::MatchCheck;
    use crate::analysis::{BooleanOp, CaseClause};
    use crate::compare::Comparison;
    #[derive(PartialEq)]
    enum Arm<'a> {
        Any,
        Atom(&'a str),
        Falsy,
    }

    fn subject(value: &TypedExpr) -> bool {
        matches!(&value.kind, ExprKind::CaseValue {subject: 0, steps} if steps.is_empty())
    }

    fn equality(expr: &TypedExpr) -> Option<(&TypedExpr, &str)> {
        let ExprKind::Compare(Comparison::ExactEqual | Comparison::Equal, value, expected) =
            &expr.kind
        else {
            return None;
        };
        let ExprKind::Atom(name) = &expected.kind else {
            return None;
        };
        Some((value, name))
    }

    fn arm(clause: &CaseClause) -> Option<Arm<'_>> {
        match (clause.checks.as_slice(), clause.guards.as_slice()) {
            ([], []) => Some(Arm::Any),
            ([MatchCheck::Predicate(test)], []) => {
                let (value, name) = equality(test)?;
                subject(value).then_some(Arm::Atom(name))
            }
            ([], [guard]) => {
                // A lowered if binds the subject, then tests the binding
                // against false and nil. Accept exactly that pure guard.
                let [(version, input)] = clause.bindings.as_slice() else {
                    return None;
                };
                let ExprKind::ShortBoolean(BooleanOp::Or, left, right) = &guard.kind else {
                    return None;
                };
                let (a, "false") = equality(left)? else {
                    return None;
                };
                let (b, "nil") = equality(right)? else {
                    return None;
                };
                let bound =
                    |v: &TypedExpr| matches!(v.kind, ExprKind::Variable(id) if id == *version);
                (subject(input) && bound(a) && bound(b)).then_some(Arm::Falsy)
            }
            _ => None,
        }
    }
    let ExprKind::Case {
        subjects: lhs,
        clauses: l,
        ..
    } = &left.kind
    else {
        return None;
    };
    let ExprKind::Case {
        subjects: rhs,
        clauses: r,
        ..
    } = &right.kind
    else {
        return None;
    };
    let ([x], [y]) = (lhs.as_slice(), rhs.as_slice()) else {
        return None;
    };
    if !matches!((&x.kind,&y.kind),(ExprKind::Variable(a),ExprKind::Variable(b)) if a == b)
        || l.len() != r.len()
    {
        return None;
    }
    l.iter()
        .zip(r)
        .map(|(a, b)| {
            if arm(a)? != arm(b)? {
                return None;
            }
            Some((&a.body, &b.body))
        })
        .collect()
}
