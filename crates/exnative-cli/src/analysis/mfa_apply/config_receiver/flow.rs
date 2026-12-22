//! Follow configuration receivers across calls on the lowered graph.
//! A summary refers to parameter *positions*, not the union of all
//! arguments ever passed to a shared function. In particular, identity(x)
//! can feed a dispatch at one call site and ordinary data at another.
mod calls;
mod clauses;
mod collect;
#[cfg(feature = "independent")]
mod concat;
mod defaults;
#[cfg(feature = "independent")]
mod delivery;
mod inputs;
#[cfg(feature = "independent")]
mod iteration;
mod list;
#[cfg(feature = "independent")]
mod mailbox;
mod project;
#[cfg(feature = "independent")]
mod sequence;
#[cfg(feature = "independent")]
mod server;
#[cfg(feature = "independent")]
pub(super) use sequence::printed;
mod summary;
mod verify;
#[cfg(feature = "independent")]
mod writes;
use super::paths::{Path, Paths};
use super::sources::{Source, Sources, field, insert, lookup, pair, via, without};
use crate::analysis::{
    ExprKind, ForCollection, ForDomain, FunctionId, LoweredFunction, MapPart, MapsOperation,
    MatchCheck, MatchStep, Projection, TypedExpr,
};
use crate::diagnostic::Span;
#[cfg(feature = "independent")]
use crate::wire::Project;
use std::collections::BTreeMap;

// Preserve the exact consuming expression across summary substitution.
// A different call on the same cell cannot discharge this site's proof.
type Site<'a> = (&'a FunctionId, &'a str);
type Receivers<'a> = BTreeMap<(Source, Site<'a>), &'a Span>;

#[derive(Default)]
struct Summary<'a> {
    returned: Sources,
    #[cfg(feature = "independent")]
    escaping: inputs::Transfers,
    #[cfg(feature = "independent")]
    sent: delivery::Deliveries,
    #[cfg(feature = "independent")]
    writes: writes::Writes,
    #[cfg(feature = "independent")]
    lists: sequence::Lists,
    receivers: Receivers<'a>,
}

struct Trace<'a, 'b> {
    owner: &'a FunctionId,
    #[cfg(feature = "independent")]
    writes: Option<writes::Writes>,
    #[cfg(feature = "independent")]
    lists: sequence::Lists,
    #[cfg(feature = "independent")]
    item: Sources,
    #[cfg(feature = "independent")]
    for_source: Sources,
    shapes: &'b crate::shapes::Shapes,
    pattern_slots: BTreeMap<usize, Sources>,
    #[cfg(feature = "independent")]
    sent: delivery::Deliveries,
    #[cfg(feature = "independent")]
    inbox: Option<&'b delivery::Inbox>,
    #[cfg(feature = "independent")]
    registered: &'b BTreeMap<String, Sources>,
    #[cfg(feature = "independent")]
    name_reads: std::collections::BTreeSet<String>,
    #[cfg(feature = "independent")]
    events: &'b server::Events,
    #[cfg(feature = "independent")]
    event_reads: std::collections::BTreeSet<server::Route>,
    #[cfg(feature = "independent")]
    callback: Option<&'a TypedExpr>,
    #[cfg(feature = "independent")]
    replacement: Option<[Sources; 2]>,
    #[cfg(feature = "independent")]
    protected: inputs::Protected,
    #[cfg(feature = "independent")]
    prefixes: BTreeMap<usize, (usize, Sources)>,
    // A literal right operand guarantees overwrites even when bound to a variable.
    literals: BTreeMap<u32, &'a TypedExpr>,
    // One trace borrows one immutable lowered body. Match an expression
    // by identity even when synthetic expressions share its source id.
    entries: BTreeMap<*const TypedExpr, Vec<(Sources, Sources)>>,
    captures: BTreeMap<*const TypedExpr, Vec<Sources>>,
    // Case subjects that are concrete closures with a known environment.
    closure_inputs: BTreeMap<(usize, Option<usize>), *const TypedExpr>,
    paths: &'b Paths,
    known: &'b BTreeMap<FunctionId, Summary<'a>>,
    dependencies: std::collections::BTreeSet<FunctionId>,
    functions: &'a BTreeMap<FunctionId, LoweredFunction>,
    receivers: Receivers<'a>,
}

impl<'a> Trace<'a, '_> {
    fn trace(
        &mut self,
        expr: &'a TypedExpr,
        vars: &BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> Sources {
        #[cfg(feature = "independent")]
        if let Some(values) = self.delivery(expr, vars, subjects) {
            return values;
        }
        #[cfg(feature = "independent")]
        if self.writes.is_some() && self.write(expr, vars, subjects) {
            return Sources::from([Source::Unknown]);
        }
        #[cfg(feature = "independent")]
        if let Some((map, key, default, guarded)) = super::callback::selection(expr) {
            let roots = self.visit(map, vars, subjects);
            let keys = self.visit(key, vars, subjects);
            let values = self.visit(default, vars, subjects);
            let mut result = lookup(&roots, &keys, self.paths);
            result.extend(defaults::map_defaults(
                values,
                &roots,
                self.shapes.exact_atoms(key.ty),
                guarded,
            ));
            return result;
        }
        #[cfg(feature = "independent")]
        if self.writes.is_some()
            && let Some((pair, default, guarded)) = super::callback::result(expr)
            && matches!(pair.kind, ExprKind::Variable(_))
        {
            let mut payload = field(1, &self.visit(pair, vars, subjects));
            let values = self.visit(default, vars, subjects);
            payload.extend(Source::fetch_defaults(&payload, values, guarded));
            return payload;
        }
        match &expr.kind {
            ExprKind::Atom(atom) => Sources::from([Source::Literal(atom.clone())]),
            #[cfg(feature = "independent")]
            // The selected clause supplies the value of a receive.
            // With no timeout there is no alternative return expression.
            ExprKind::ActorReceive {
                matcher,
                after: None,
                ..
            } => self.visit(matcher, vars, subjects),
            ExprKind::Tuple(fields)
                if matches!(
                    self.shapes.get(expr.ty),
                    Some(crate::shapes::Shape::Closure { .. })
                ) =>
            {
                self.closure(expr, fields, vars, subjects)
            }
            ExprKind::Tuple(fields)
                if fields.len() == 3 && expr.first_tuple_atom() == Some("via") =>
            {
                let providers = self.visit(&fields[1], vars, subjects);
                self.visit(&fields[2], vars, subjects);
                via(providers)
            }
            ExprKind::Variable(v) => vars
                .get(v)
                .cloned()
                .unwrap_or_else(|| Sources::from([Source::Unknown])),
            ExprKind::CaseValue { subject, steps } => {
                let Some(values) = subjects.get(*subject) else {
                    return Sources::from([Source::Unknown]);
                };
                let (member, fields) = match steps.as_slice() {
                    [MatchStep::Variant(id), rest @ ..] => (Some(*id), rest),
                    rest => (None, rest),
                };
                if let [MatchStep::Field(index), rest @ ..] = fields
                    && let Some(site) = self.closure_inputs.get(&(*subject, member))
                    && let Some(capture) =
                        self.captures.get(site).and_then(|items| items.get(*index))
                {
                    return self.project(capture, rest);
                }
                self.project(values, steps)
            }
            ExprKind::Project {
                value,
                projection:
                    Projection::TupleElement(i) | Projection::ActorTupleElement { index: i, .. },
            } => field(*i, &self.visit(value, vars, subjects)),
            // get_all_env/1 appends one optional [{key, value}] per
            // setting. Retain each key until a keyword lookup selects it.
            ExprKind::ListAppend(entry, rest) => {
                let left = self.visit(entry, vars, subjects);
                let mut entries = self.visit(rest, vars, subjects);
                #[cfg(feature = "independent")]
                if self.writes.is_some() {
                    return self.join(&[(entry, left), (rest, entries)]);
                }
                #[cfg(not(feature = "independent"))]
                let _ = left;
                if let ExprKind::EnvRead { cell, present, .. } = &entry.kind
                    && let ExprKind::List { items, tail: None } = &present.kind
                    && let [pair] = items.as_slice()
                    && let ExprKind::Tuple(fields) = &pair.kind
                    && let [key, value] = fields.as_slice()
                    && let ExprKind::Atom(name) = &key.kind
                    && matches!(value.kind, ExprKind::EnvValue)
                {
                    entries.insert(Source::Entry(*cell, name.clone(), Vec::new()));
                    entries
                } else {
                    Sources::from([Source::Unknown])
                }
            }
            ExprKind::EnvRead { cell, present, .. }
                if matches!(&present.kind, ExprKind::Tuple(items)
                    if matches!(items.as_slice(), [tag, value]
                        if matches!(&tag.kind, ExprKind::Atom(name) if name == "ok")
                            && matches!(value.kind, ExprKind::EnvValue))) =>
            {
                for child in expr.children() {
                    self.visit(child, vars, subjects);
                }
                Sources::from([Source::Fetched(*cell)])
            }
            ExprKind::EnvRead { cell, present, .. }
                if matches!(present.kind, ExprKind::EnvValue) =>
            {
                for child in expr.children() {
                    self.visit(child, vars, subjects);
                }
                #[cfg(feature = "independent")]
                let site = self.writes.as_ref().map(|_| std::ptr::from_ref(expr));
                #[cfg(not(feature = "independent"))]
                let site = None;
                Sources::from([Source::Cell(*cell, None, Vec::new(), site)])
            }
            ExprKind::Maps {
                operation: MapsOperation::List(MapPart::Entries),
                operands,
                ..
            } => self.visit(&operands[0], vars, subjects),
            ExprKind::Maps {
                operation: MapsOperation::Take,
                operands,
                ..
            } => {
                let keys = self.visit(&operands[0], vars, subjects);
                let roots = self.visit(&operands[1], vars, subjects);
                let mut result = pair(0, lookup(&roots, &keys, self.paths));
                result.extend(pair(1, without(roots, &keys)));
                result
            }
            ExprKind::Tuple(fields) => {
                let mut result = Sources::new();
                for (position, value) in fields.iter().enumerate() {
                    result.extend(super::sources::tuple_field(
                        position,
                        Some(expr.ty.canonical_key()),
                        self.visit(value, vars, subjects),
                    ));
                }
                result
            }
            #[cfg(feature = "independent")]
            ExprKind::ListAccess(crate::analysis::ListAccess::Tail, value) => {
                Source::tail(self.visit(value, vars, subjects), 1, self.paths)
            }
            #[cfg(feature = "independent")]
            ExprKind::ListAccess(crate::analysis::ListAccess::Head, value) => {
                Source::list_projection(
                    &self.visit(value, vars, subjects),
                    Some(crate::analysis::ListEnd::First),
                    self.paths,
                )
            }
            #[cfg(feature = "independent")]
            ExprKind::ListEndpoint {
                list, end, default, ..
            } => {
                let mut values = Source::list_projection(
                    &self.visit(list, vars, subjects),
                    Some(*end),
                    self.paths,
                );
                if let Some(other) = default {
                    values.extend(self.visit(other, vars, subjects));
                }
                values
            }
            #[cfg(feature = "independent")]
            ExprKind::ForReduce {
                source,
                initial,
                body,
                ..
            } => {
                let incoming = self.visit(source, vars, subjects);
                self.visit(initial, vars, subjects);
                let outer = std::mem::replace(&mut self.for_source, incoming);
                self.visit(body, vars, subjects);
                self.for_source = outer;
                Sources::from([Source::Unknown])
            }
            #[cfg(feature = "independent")]
            ExprKind::ForSource { .. } => self.for_source.clone(),
            #[cfg(feature = "independent")]
            ExprKind::ForLoop {
                source,
                domain: ForDomain::List(_),
                body,
            } => {
                let incoming = self.visit(source, vars, subjects);
                let items = self.items(incoming, body, vars);
                let outer = std::mem::replace(&mut self.item, items);
                self.visit(body, vars, subjects);
                self.item = outer;
                Sources::from([Source::Unknown])
            }
            #[cfg(feature = "independent")]
            ExprKind::ForItem { .. } if !self.item.is_empty() => self.item.clone(),
            ExprKind::ForCollect {
                collection: ForCollection::Map { .. },
                seed,
                body,
                ..
            } if let ExprKind::ForLoop {
                source,
                domain: ForDomain::List(_) | ForDomain::Map,
                body,
            } = &body.kind =>
            {
                let seed = seed
                    .as_deref()
                    .map(|v| self.visit(v, vars, subjects))
                    .unwrap_or_default();
                let incoming = self.visit(source, vars, subjects);
                self.visit(body, vars, subjects);
                self.collected(
                    source,
                    collect::projection(self.functions, body, None, |selector| {
                        if let ExprKind::Variable(version) = selector.kind
                            && let Some(values) = vars.get(&version)
                            && !values.is_empty()
                            && values
                                .iter()
                                .all(|v| matches!(v, Source::Literal(_) | Source::Parameter(..)))
                        {
                            return values.clone();
                        }
                        self.shapes
                            .exact_atoms(selector.ty)
                            .map(|names| names.iter().cloned().map(Source::Literal).collect())
                            .unwrap_or_else(|| Sources::from([Source::Unknown]))
                    }),
                    incoming,
                    seed,
                    expr.ty.canonical_key(),
                )
            }
            ExprKind::List { .. } => self.list(expr, vars, subjects),
            ExprKind::Map(entries) => {
                let mut roots = Sources::new();
                let mut fields_written = Vec::new();
                for (key, value) in entries {
                    let keys = self.visit(key, vars, subjects);
                    let fields = self.visit(value, vars, subjects);
                    if self
                        .shapes
                        .alternatives(&key.ty)
                        .iter()
                        .any(|k| k.is_atom())
                    {
                        roots = insert(roots, &keys, fields.clone(), expr.ty.canonical_key());
                        fields_written.push((keys, fields));
                    }
                }
                self.entries
                    .insert(std::ptr::from_ref(expr), fields_written);
                roots
            }
            ExprKind::MapPut {
                map, key, value, ..
            } => {
                let roots = self.visit(map, vars, subjects);
                let keys = self.visit(key, vars, subjects);
                let fields = self.visit(value, vars, subjects);
                // Numeric stores replace an earlier atom even though
                // the new value itself cannot name a module.
                #[cfg(feature = "independent")]
                let fields = if self.writes.is_some()
                    && self.shapes.singleton_atom(key.ty).is_some()
                    && (value.ty.is_integer() || value.ty.is_float())
                {
                    Sources::from([Source::Stored(value.ty.canonical_key(), None)])
                } else {
                    fields
                };
                if self
                    .shapes
                    .alternatives(&key.ty)
                    .iter()
                    .any(|k| k.is_atom())
                {
                    insert(roots, &keys, fields, expr.ty.canonical_key())
                } else {
                    roots
                }
            }
            ExprKind::Maps {
                operation: MapsOperation::Merge,
                operands,
                ..
            } => {
                let seed = self.visit(&operands[0], vars, subjects);
                let incoming = self.visit(&operands[1], vars, subjects);
                self.overlay(&operands[1], incoming, seed, expr.ty.canonical_key())
            }
            ExprKind::MapFetch { map, key, .. } => {
                let roots = self.visit(map, vars, subjects);
                let keys = self.visit(key, vars, subjects);
                pair(1, lookup(&roots, &keys, self.paths))
            }
            ExprKind::Maps {
                operation: MapsOperation::Remove,
                operands,
                ..
            } => {
                let keys = self.visit(&operands[0], vars, subjects);
                let roots = self.visit(&operands[1], vars, subjects);
                without(roots, &keys)
            }
            ExprKind::KeywordGet { .. } | ExprKind::MapGet { .. } => {
                self.lookup_default(expr, vars, subjects)
            }
            ExprKind::MapField { value, name, .. } => lookup(
                &self.visit(value, vars, subjects),
                &Sources::from([Source::Literal(name.clone())]),
                self.paths,
            ),
            ExprKind::MapGetRequired { map, key, .. } => {
                let roots = self.visit(map, vars, subjects);
                let keys = self.visit(key, vars, subjects);
                lookup(&roots, &keys, self.paths)
            }
            ExprKind::Block(items) => {
                let mut last = Sources::new();
                for item in items {
                    last = self.visit(item, vars, subjects)
                }
                last
            }
            ExprKind::Case {
                subjects: inputs,
                module_subject,
                clauses,
                ..
            } => self.trace_case(inputs, *module_subject, clauses, vars, subjects),
            #[cfg(feature = "independent")]
            ExprKind::GenServerStart(plan) => self.server(expr, plan, vars, subjects),
            #[cfg(feature = "independent")]
            ExprKind::GenServerRequest(request)
                if request.kind.is_call()
                    || matches!(
                        request.kind,
                        crate::analysis::RequestKind::Cast
                            | crate::analysis::RequestKind::GetState
                            | crate::analysis::RequestKind::ReplaceState
                            | crate::analysis::RequestKind::ChangeCode
                    ) =>
            {
                self.request(expr, request, vars, subjects)
            }
            #[cfg(not(feature = "independent"))]
            // The lowered init/1 call uses an actor input placeholder.
            // Resolve its parameter against the value passed at startup,
            // including a snapshot taken before an environment write.
            ExprKind::GenServerStart(plan)
                if matches!(&plan.init.kind, ExprKind::Call(_, args)
                    if matches!(args.as_slice(), [arg] if matches!(arg.kind, ExprKind::ActorCallback))) =>
            {
                let ExprKind::Call(id, _) = &plan.init.kind else {
                    unreachable!()
                };
                let start = self.visit(&plan.argument, vars, subjects);
                self.call(
                    id,
                    std::slice::from_ref(&plan.argument),
                    &[start],
                    &plan.init,
                );
                for child in expr.children() {
                    if !std::ptr::eq(child, &plan.argument) && !std::ptr::eq(child, &plan.init) {
                        self.visit(child, vars, subjects);
                    }
                }
                Sources::from([Source::Unknown])
            }
            ExprKind::Call(id, inputs)
            | ExprKind::TailCall {
                target: id,
                args: inputs,
                ..
            } => self.invoke(id, inputs, expr, vars, subjects),
            _ => {
                // Descendants may contain a dispatch. A comparison or a
                // container does not itself forward an atom to its caller.
                for child in expr.children() {
                    self.visit(child, vars, subjects);
                }
                Sources::from([Source::Unknown])
            }
        }
    }
}
