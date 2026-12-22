//! Normalize nested matches before type analysis. Evaluation happens in
//! source order, while the expanded variable versions determine visibility.
//! For example, in {x = new(), x} the second operand reads the old binding
//! and the next statement reads the new one.
use crate::wire::{
    BuildSegment, Clause, Expr, ForResult, ForStep, Function, Implementation, Node, NumericBitSize,
    Pattern, PatternNode, WithStep,
};
use std::mem;

pub(super) fn normalize(functions: &mut [Function], limit: u32) {
    for function in functions {
        let mut pass = Pass(limit);
        match &mut function.implementation {
            Some(Implementation::Direct { params, body }) => {
                if let Some(max) = params.iter().max() {
                    pass.0 = pass.0.max(max + 1);
                }
                pass.scope(body);
                tail_position(body);
            }
            Some(Implementation::Clauses { clauses, .. }) => {
                pass.clauses(clauses);
                for clause in clauses {
                    tail_position(&mut clause.body);
                }
            }
            None => (),
        }
    }
}

// Tail calls replace their caller. Traverse only expressions that
// return the enclosing function's result without further work.
fn tail_position(expr: &mut Expr) {
    match &mut expr.node {
        Node::Block { items } => {
            if let Some(last) = items.last_mut() {
                tail_position(last);
            }
        }
        Node::Case { clauses, .. } | Node::Receive { clauses, .. } => {
            for clause in clauses {
                tail_position(&mut clause.body);
            }
            if let Node::Receive {
                timeout: Some((_, body)),
                ..
            } = &mut expr.node
            {
                tail_position(body);
            }
        }
        Node::Cond { entries } => {
            for (_, body) in entries {
                tail_position(body);
            }
        }
        Node::With {
            success,
            failure_frame,
            ..
        } => {
            if let Some(frame) = failure_frame {
                frame.caller = None;
            }
            tail_position(success);
        }
        _ => {}
    }
}

mod children;

struct Pass(u32);

fn derived(origin: &Expr, suffix: &str, node: Node) -> Expr {
    Expr {
        id: format!("{}.{suffix}", origin.id),
        span: origin.span.clone(),
        node,
    }
}

fn replace(expr: &mut Expr, suffix: &str, node: Node) -> Expr {
    let new = derived(expr, suffix, node);
    mem::replace(expr, new)
}

// A container of literal values or versioned reads can stay in place
// when a sibling's block moves out to the enclosing sequence. Keeping
// its shape visible lets analysis recognize e.g. {:local, name} and [].
fn inert(value: &Expr) -> bool {
    match &value.node {
        Node::Atom { .. }
        | Node::Binary { .. }
        | Node::Bitstring { .. }
        | Node::Float { .. }
        | Node::Integer { .. }
        | Node::Variable { .. } => true,
        Node::Tuple { items } | Node::List { items, tail: None } => items.iter().all(inert),
        _ => false,
    }
}

impl Pass {
    fn clauses(&mut self, clauses: &mut [Clause]) {
        for c in clauses {
            self.scope(&mut c.body)
        }
    }

    fn scope(&mut self, expr: &mut Expr) {
        let mut items = self.prepare(expr);
        if !items.is_empty() {
            let value = replace(expr, "ordered", Node::Block { items: vec![] });
            items.push(value);
            children::expose(self, &mut items);
            expr.node = Node::Block { items };
        }
    }

    // Save once, even if the pattern discards the entire value. A match
    // used as an operand must return its input after checking the pattern.
    fn save(&mut self, value: &mut Expr) -> Expr {
        let version = self.0;
        self.0 += 1;
        let original = replace(value, "saved", Node::Variable { version });
        let pattern = Pattern {
            span: value.span.clone(),
            node: PatternNode::Variable {
                version: Some(version),
            },
        };
        Expr {
            id: format!("{}.save", original.id),
            span: original.span.clone(),
            node: Node::Assignment {
                pattern: Box::new(pattern),
                value: Box::new(original),
            },
        }
    }

    fn operand(&mut self, expr: &mut Expr) -> Vec<Expr> {
        let mut prefix = self.prepare(expr);
        if let Node::Assignment { value, .. } = &mut expr.node {
            let saved = self.save(value);
            let reference = derived(
                value,
                "result",
                Node::Variable {
                    version: self.0 - 1,
                },
            );
            value.id = format!("{}.match-input", expr.id);
            prefix.push(saved);
            prefix.push(mem::replace(expr, reference));
        }
        prefix
    }

    fn operands<'a>(&mut self, values: impl IntoIterator<Item = &'a mut Expr>) -> Vec<Expr> {
        let parts: Vec<_> = values
            .into_iter()
            .map(|value| (self.operand(value), value))
            .collect();
        if parts.iter().all(|(prefix, _)| prefix.is_empty()) {
            return vec![];
        }
        let mut items = vec![];
        for (prefix, value) in parts {
            items.extend(prefix);
            // An earlier effect must run before a later operand's prefix.
            if !inert(value) {
                items.push(self.save(value));
            }
        }
        items
    }

    fn prepare(&mut self, expr: &mut Expr) -> Vec<Expr> {
        let mut prefix = vec![];
        match &mut expr.node {
            Node::Block { items } => {
                if let Some(mut last) = items.pop() {
                    for mut item in mem::take(items) {
                        prefix.extend(self.prepare(&mut item));
                        prefix.push(item);
                    }
                    prefix.extend(self.prepare(&mut last));
                    *expr = last;
                }
            }
            Node::Assignment { value, .. }
            | Node::Field {
                receiver: value, ..
            }
            | Node::Raise { message: value, .. }
            | Node::AtomWords { value }
            | Node::EnumerableDelegate { source: value, .. } => return self.operand(value),
            Node::Case { subject, clauses } => {
                prefix = self.operand(subject);
                self.clauses(clauses);
            }
            Node::Receive {
                clauses, timeout, ..
            } => {
                self.clauses(clauses);
                if let Some((duration, body)) = timeout {
                    prefix = self.operand(duration);
                    self.scope(body);
                }
            }
            Node::Try {
                body,
                success,
                cleanup,
                rescues,
                catches,
                exits,
                errors,
            } => {
                self.scope(body);
                if let Some(clauses) = success {
                    self.clauses(clauses)
                }
                for item in rescues {
                    self.scope(&mut item.body)
                }
                self.clauses(catches);
                self.clauses(exits);
                self.clauses(errors);
                if let Some(body) = cleanup {
                    self.scope(body)
                }
            }
            Node::Cond { entries } => {
                let mut rest = mem::take(entries).into_iter();
                for (mut condition, mut body) in rest.by_ref() {
                    let before = self.operand(&mut condition);
                    self.scope(&mut body);
                    if before.is_empty() {
                        entries.push((condition, body));
                        continue;
                    }
                    // Earlier conditions short-circuit. Enter this scope
                    // only on their failure, and keep the matched variables
                    // visible in the successful body.
                    let truth = || Node::Atom {
                        value: "true".into(),
                        inspected: None,
                        ansi: None,
                    };
                    let always = derived(&condition, "always", truth());
                    let mut inner = vec![(condition, body)];
                    let tail = rest.collect::<Vec<_>>();
                    if !tail.is_empty() {
                        let mut fallback =
                            derived(&always, "fallback", Node::Cond { entries: tail });
                        self.scope(&mut fallback);
                        inner.push((derived(&always, "next", truth()), fallback));
                    }
                    let mut items = before;
                    items.push(derived(&always, "branch", Node::Cond { entries: inner }));
                    let block = derived(&always, "scope", Node::Block { items });
                    if entries.is_empty() {
                        *expr = block
                    } else {
                        entries.push((always, block))
                    }
                    break;
                }
            }
            Node::With {
                steps,
                success,
                otherwise,
                ..
            } => {
                for mut step in mem::take(steps) {
                    match &mut step {
                        WithStep::Effect { value } => {
                            steps.extend(self.prepare(value).into_iter().map(effect))
                        }
                        WithStep::Assignment { value, .. } => {
                            steps.extend(self.operand(value).into_iter().map(effect))
                        }
                        WithStep::Generator { value, .. } => self.scope(value),
                    }
                    steps.push(step)
                }
                self.scope(success);
                if let Some(clauses) = otherwise {
                    self.clauses(clauses)
                }
            }
            Node::For {
                steps,
                result,
                source_reducer,
            } => {
                for mut step in mem::take(steps) {
                    match &mut step {
                        ForStep::Generator { value, .. } => self.scope(value),
                        ForStep::Filter { value, .. } => {
                            steps.extend(self.prepare(value).into_iter().map(|value| {
                                ForStep::Filter {
                                    value,
                                    check_truth: false,
                                }
                            }))
                        }
                    }
                    steps.push(step)
                }
                match result.as_mut() {
                    ForResult::Collect { body, into, .. } => {
                        if let Some(expr) = into {
                            self.scope(expr)
                        }
                        self.scope(body)
                    }
                    ForResult::Reduce { initial, clauses } => {
                        self.scope(initial);
                        self.clauses(clauses)
                    }
                }
                if let Some(expr) = source_reducer {
                    self.scope(expr)
                }
            }
            Node::Tuple { items }
            | Node::Call { args: items, .. }
            | Node::Closure {
                captures: items, ..
            } => return self.operands(items),
            Node::Invoke { callee, args }
            | Node::DynamicCall {
                receiver: callee,
                args,
                ..
            } => return self.operands(std::iter::once(callee.as_mut()).chain(args)),
            Node::List { items, tail } => {
                return self.operands(items.iter_mut().chain(tail.as_deref_mut()));
            }
            Node::Map { entries } => {
                return self.operands(entries.iter_mut().flat_map(|(k, v)| [k, v]));
            }
            Node::MapUpdate { map, key, value } => {
                return self.operands([map.as_mut(), key.as_mut(), value.as_mut()]);
            }
            Node::MapUpdateBatch { map, entries, .. } => {
                return self.operands(
                    std::iter::once(map.as_mut())
                        .chain(entries.iter_mut().flat_map(|(k, v)| [k, v])),
                );
            }
            Node::Struct { fields, .. } => return self.operands(fields.iter_mut().map(|(_, v)| v)),
            Node::BitBuild { segments } => {
                let mut values = vec![];
                for segment in segments {
                    match segment {
                        BuildSegment::Literal { value } | BuildSegment::Unicode { value, .. } => {
                            values.push(value)
                        }
                        BuildSegment::Integer { value, size, .. }
                        | BuildSegment::Float { value, size, .. } => {
                            values.push(value);
                            if let NumericBitSize::Variable { value, .. } = size {
                                values.push(value)
                            }
                        }
                        BuildSegment::Slice { value, size, .. } => {
                            values.push(value);
                            values.extend(size.iter_mut())
                        }
                        BuildSegment::Unsupported { .. } => (),
                    }
                }
                return self.operands(values);
            }
            Node::Stacktrace
            | Node::Atom { .. }
            | Node::Integer { .. }
            | Node::Float { .. }
            | Node::Binary { .. }
            | Node::RegexProgram { .. }
            | Node::Bitstring { .. }
            | Node::Variable { .. }
            | Node::FunctionRef { .. }
            | Node::Unsupported { .. } => (),
        }
        prefix
    }
}

fn effect(expr: Expr) -> WithStep {
    match expr.node {
        Node::Assignment { pattern, value } => WithStep::Assignment {
            pattern: *pattern,
            value: *value,
            span: Some(expr.span),
        },
        _ => WithStep::Effect { value: expr },
    }
}
