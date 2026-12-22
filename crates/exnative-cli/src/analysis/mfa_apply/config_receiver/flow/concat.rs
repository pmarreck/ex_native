//! Joining lists preserves the first and last provider of a field.
//! Exclude a candidate only if another operand always supplies its key.
mod ends;
mod forward;
use super::super::sources::{Key, Side};
use super::{ExprKind, FunctionId, Source, Sources, Trace, TypedExpr};
use crate::analysis::mfa_apply::config_receiver::sources::Selection;
use std::collections::BTreeSet;

// A runtime list has unknown length, but a chain of literal fragments can
// put a known endpoint farther away than either of two individual lists.
// Count those slots in the existing syntax walk, once per source site.
// Calls do not recurse into other functions, so the bound stays finite.
pub(super) fn list_bound(program: &crate::analysis::Program, largest: usize) -> usize {
    let mut bound = Bound {
        program,
        largest,
        widest: 0,
        joined: 0,
        appends: false,
    };
    let mut prefixes = 0usize;
    for function in program.functions.values() {
        let mut added = 0;
        bound.visit(&function.body, &mut added);
        prefixes = prefixes.max(added);
    }
    if bound.appends {
        let extra = bound.largest.max(prefixes.saturating_mul(bound.widest));
        bound.joined.max(bound.largest.saturating_add(extra))
    } else {
        bound.largest
    }
}

struct Bound<'a> {
    program: &'a crate::analysis::Program,
    largest: usize,
    widest: usize,
    joined: usize,
    appends: bool,
}

impl Bound<'_> {
    // Return the number of explicit list slots contributed to a parent
    // append. Do not count literals nested in an element or an ordinary
    // function argument as part of the outer list.
    fn visit(&mut self, expr: &TypedExpr, added: &mut usize) -> usize {
        let append = match &expr.kind {
            ExprKind::ListAppend(..) => true,
            ExprKind::Call(id, _) | ExprKind::TailCall { target: id, .. } => {
                let concat = id.module == "ExNative.Native.EnumFinite"
                    && self
                        .program
                        .functions
                        .get(id)
                        .is_some_and(|f| native_concat(id, f));
                // A forwarding helper may reorder its arguments or call
                // another constructor. Bound its contribution by the
                // largest prefix without walking the call graph again.
                if (!concat || self.appends) && self.program.shapes.is_list_domain(expr.ty) {
                    *added = added.saturating_add(1);
                }
                concat
            }
            _ => false,
        };
        self.appends |= append;
        let width = match &expr.kind {
            ExprKind::ConsVariants { items, tail, .. } if tail.ty.is_atom() => {
                self.largest = self.largest.max(items.len().saturating_add(1));
                0
            }
            ExprKind::List { items, tail } => {
                self.largest = self.largest.max(items.len());
                if tail.is_some() && items.iter().all(|item| item.ty.is_atom()) {
                    self.appends = true;
                    self.widest = self.widest.max(items.len());
                    *added = added.saturating_add(1);
                }
                items.len()
            }
            _ => 0,
        };
        let mut joined = 0usize;
        for child in expr.children() {
            let slots = self.visit(child, added);
            if append {
                joined = joined.saturating_add(slots);
            }
        }
        if append {
            self.joined = self.joined.max(joined);
            joined
        } else {
            width
        }
    }
}

fn native_concat(id: &FunctionId, f: &super::LoweredFunction) -> bool {
    id.module == "ExNative.Native.EnumFinite" && f.native_helper && f.origin.name == "concat"
}

// The location of each element, including untracked data, determines
// which configuration row a later lookup can select.
fn atom_rows<'a>(
    items: &'a [TypedExpr],
    resolve: impl Fn(&'a TypedExpr) -> Option<Sources>,
) -> Option<Sources> {
    use super::super::sources::projection::Ordinal;
    let mut values = Sources::new();
    for (i, item) in items.iter().enumerate() {
        if !item.ty.is_atom() {
            return None;
        }
        let roots = match &item.kind {
            ExprKind::Atom(atom) => Sources::from([Source::Literal(atom.clone())]),
            _ => resolve(item)?,
        };
        values.extend(Source::elements(Some(Ordinal::new(i, items.len())), roots));
    }
    Some(super::list::literal_roots(values, items.len()))
}

impl<'a> Trace<'a, '_> {
    pub(super) fn is_concat(&self, id: &FunctionId) -> bool {
        id.module == "ExNative.Native.EnumFinite"
            && self.functions.get(id).is_some_and(|f| native_concat(id, f))
    }

    // The ordinary summary has already accounted for calls and effects.
    // Work back from each operand to its caller's argument without
    // evaluating it again. Argument order can change at every hop.
    pub(super) fn forwarded_append(&self, id: &FunctionId, args: &[Sources]) -> Option<Sources> {
        if self.paths.max_list == 0 {
            return None;
        }
        let chain = self.append_chain(id)?;
        let supplied = |expr| match chain.resolve(expr)? {
            forward::Operand::Local(value) => {
                self.static_operand(value).map(std::borrow::Cow::Owned)
            }
            forward::Operand::Argument(slot) => args.get(slot).map(std::borrow::Cow::Borrowed),
        };
        let operand = |expr: &'a TypedExpr| {
            let ExprKind::List { items, tail } = &expr.kind else {
                return supplied(expr);
            };
            let rows = atom_rows(items, |item| supplied(item).map(|s| s.into_owned()))?;
            // A list operand can itself have a tail. Include it before
            // computing the offset of the other operand.
            let rows = match tail {
                Some(rest) => self.append_positions(&rows, supplied(rest)?.as_ref())?,
                None => rows,
            };
            Some(std::borrow::Cow::Owned(rows))
        };
        let rows = operand(chain.left)?;
        match chain.right {
            Some(right) => self.append_positions(rows.as_ref(), operand(right)?.as_ref()),
            None => Some(rows.into_owned()),
        }
    }

    fn static_operand(&self, expr: &'a TypedExpr) -> Option<Sources> {
        // A getter inside this wrapper can run after a write in one
        // of its arguments. Use the exact call site from the summary.
        let read = match &expr.kind {
            ExprKind::Call(target, _) | ExprKind::TailCall { target, .. } => {
                &self.functions.get(target)?.body
            }
            _ => expr,
        };
        if let Some(cell) = super::calls::snapshot_getter(read) {
            return self.snapshot_source(cell, expr);
        }
        let ExprKind::List { items, tail: None } = &expr.kind else {
            return self.fixed_getter(expr);
        };
        atom_rows(items, |_| None)
    }

    fn append_operands(&self, body: &'a TypedExpr) -> Option<(&'a TypedExpr, &'a TypedExpr)> {
        match &body.kind {
            ExprKind::ListAppend(left, right) => Some((left, right)),
            ExprKind::Call(target, args) | ExprKind::TailCall { target, args, .. }
                if self.is_concat(target) && args.len() == 2 =>
            {
                Some((&args[0], &args[1]))
            }
            _ => None,
        }
    }

    // Branches contribute alternative lengths. Rows of a single literal
    // share one length and must stay together. An empty alternative can
    // move the first row on the right all the way to index zero.
    fn layouts(&self, input: &Sources) -> Option<Vec<Sources>> {
        let mut grouped = std::collections::BTreeMap::<usize, Sources>::new();
        let mut alternatives = Vec::new();
        for root in input {
            match root {
                Source::Values(Some(row), _) => {
                    grouped.entry(row.len).or_default().insert(root.clone());
                }
                Source::Window(..) => alternatives.push(root.append_slice(self.paths)?),
                Source::Cell(cell, None, keys, Some(site)) if keys.is_empty() => {
                    if let Some(rows) = self.paths.stored_appends.get(&(*cell, site.addr())) {
                        // Stored layouts contain only ordinals and empty
                        // alternatives, so this cannot follow another read.
                        alternatives.extend(self.layouts(rows)?);
                    } else {
                        alternatives.push(Sources::from([root.clone()]));
                    }
                }
                Source::Cell(_, None, ..) | Source::ListLength(_) => {
                    alternatives.push(Sources::from([root.clone()]));
                }
                _ => return None,
            }
        }
        alternatives.extend(grouped.into_values());
        (!alternatives.is_empty()).then_some(alternatives)
    }

    pub(super) fn append_positions(&self, left: &Sources, right: &Sources) -> Option<Sources> {
        let mut result = Sources::new();
        let right = self.layouts(right)?;
        for a in self.layouts(left)? {
            for b in &right {
                result.extend(self.append_pair(&a, b)?);
            }
        }
        Some(result)
    }

    // Row numbers identify original configuration sites. Ordinals count
    // positions in the combined list, including literal elements.
    fn append_pair(&self, left: &Sources, right: &Sources) -> Option<Sources> {
        use super::super::sources::{Position, projection::Ordinal};
        let mut rows = Vec::new();
        let mut len = 0usize;
        for roots in [left, right] {
            let root = roots.first()?;
            match root {
                Source::ListLength(size) if roots.len() == 1 => len = len.checked_add(*size)?,
                Source::Cell(cell, None, keys, site) if roots.len() == 1 && keys.is_empty() => {
                    let Some(active) = self.append_rows(*cell, site.map(|p| p.addr())) else {
                        // A different store can change the offset. Preserve
                        // both operands' possible elements until the read
                        // sites identify the reaching assignments.
                        return self.unbounded_append(left, right);
                    };
                    let size = active.len();
                    for (offset, row) in active.into_iter().enumerate() {
                        // Keyword and map lists have their own projection rules.
                        self.paths.row_atoms(*cell, row)?;
                        let value =
                            Source::Cell(*cell, Some(Position::Row(row)), Vec::new(), *site);
                        rows.push((len + offset, value));
                    }
                    len = len.checked_add(size)?;
                }
                Source::Values(Some(first), _) => {
                    for item in roots {
                        let Source::Values(Some(pos), inner) = item else {
                            return None;
                        };
                        if pos.len != first.len {
                            return None;
                        }
                        rows.push((len + pos.index, *inner.clone()));
                    }
                    len = len.checked_add(first.len)?;
                }
                _ => return None,
            }
        }
        if len > self.paths.max_list {
            return self.unbounded_append(left, right);
        }
        if rows.is_empty() {
            return Some(Sources::from([Source::ListLength(len)]));
        }
        Some(
            rows.into_iter()
                .map(|(i, value)| Source::Values(Some(Ordinal::new(i, len)), Box::new(value)))
                .collect(),
        )
    }

    // A write can replace the startup list entirely. Recover exact
    // positions only when the read sees one complete assignment.
    fn append_rows(&self, cell: usize, read: Option<usize>) -> Option<Vec<usize>> {
        use super::super::paths::RowSource;
        if let Some(size) = self.paths.fixed_length(cell) {
            return Some((0..size).collect());
        }
        if let Some(read) = read
            && self
                .paths
                .startup_appends
                .get(&cell)
                .is_some_and(|reads| reads.contains(&read))
        {
            return Some((0..self.paths.initial_atom_len(cell)?).collect());
        }
        let sources = self.paths.row_sources.get(&cell)?;
        let reaching = sources.reads.get(&read?)?;
        if reaching.len() != 1 {
            return None;
        }
        let origin = reaching.first()?;
        let mut rows = Vec::new();
        for row in 0..self.paths.list_len(cell)? {
            if sources.rows.get(&row).unwrap_or(&RowSource::Startup) == origin {
                let position = self.paths.row_ordinal(cell, row)?;
                rows.push((position, row));
            }
        }
        rows.sort_unstable_by_key(|(pos, _)| pos.index);
        if rows.is_empty()
            || rows.iter().enumerate().any(|(i, (pos, row))| {
                pos.len != rows.len() || pos.index != i || sources.forwarded.contains_key(row)
            })
        {
            return None;
        }
        Some(rows.into_iter().map(|(_, row)| row).collect())
    }

    fn unbounded_append(&self, left: &Sources, right: &Sources) -> Option<Sources> {
        for root in left.iter().chain(right) {
            match root {
                Source::Cell(cell, None, keys, _) if keys.is_empty() => {
                    self.paths.row_atoms(*cell, 0)?;
                }
                Source::Values(Some(_), _) | Source::ListLength(_) => (),
                _ => return None,
            }
        }
        let roots = left.union(right).cloned().collect();
        Some(Source::slice(&roots, false, None, self.paths))
    }

    // A caller may be visited before a zero-arity wrapper's summary
    // exists. Seed only forwarding getters and a single direct append.
    pub(super) fn fixed_forwarder(&self, id: &FunctionId) -> Option<Sources> {
        let body = self.forwarded_body(&self.functions.get(id)?.body)?;
        let Some((left, right)) = self.append_operands(body) else {
            return self.fixed_getter(body);
        };
        self.append_positions(&self.fixed_getter(left)?, &self.fixed_getter(right)?)
    }

    fn fixed_getter(&self, input: &'a TypedExpr) -> Option<Sources> {
        let cell = super::calls::snapshot_getter(self.forwarded_body(input)?)?;
        self.paths.fixed_length(cell)?;
        (!self.traces_reads(cell))
            .then(|| Sources::from([Source::Cell(cell, None, Vec::new(), None)]))
    }

    fn forwarded_body(&self, mut body: &'a TypedExpr) -> Option<&'a TypedExpr> {
        let mut seen = BTreeSet::new();
        loop {
            match &body.kind {
                ExprKind::Call(target, args) | ExprKind::TailCall { target, args, .. }
                    if args.is_empty() && seen.insert(target) =>
                {
                    body = &self.functions.get(target)?.body;
                }
                _ => return Some(body),
            }
        }
    }

    pub(super) fn join(&self, parts: &[(&'a TypedExpr, Sources)]) -> Sources {
        let mut result = Sources::new();
        let mut seen = BTreeSet::new();
        for (expr, values) in parts {
            for value in values {
                let Source::Member(
                    Selection {
                        key: Key::Literal(key),
                        ..
                    },
                    _,
                    _,
                    side,
                ) = value
                else {
                    result.insert(value.clone());
                    continue;
                };
                // Concatenation preserves every row, including an entry
                // shadowed by the same key in a different part.
                result.insert(value.clone().on_side(Side::Each));
                if matches!(side, Side::First | Side::Both) && !seen.contains(key) {
                    result.insert(value.clone().on_side(Side::First));
                }
            }
            self.definite(self.literal(expr).unwrap_or(expr), &mut seen);
        }
        seen.clear();
        for (expr, values) in parts.iter().rev() {
            for value in values {
                if let Source::Member(
                    Selection {
                        key: Key::Literal(key),
                        ..
                    },
                    _,
                    _,
                    side,
                ) = value
                    && matches!(side, Side::Last | Side::Both)
                    && !seen.contains(key)
                {
                    result.insert(value.clone().on_side(Side::Last));
                }
            }
            self.definite(self.literal(expr).unwrap_or(expr), &mut seen);
        }
        result
    }

    // A parameter may supply the value. Only literal keys are guaranteed.
    // Follow a single return path and stop at recursion or a branch.
    pub(super) fn definite(&self, mut expr: &'a TypedExpr, keys: &mut BTreeSet<String>) {
        let mut seen = BTreeSet::new();
        loop {
            match &expr.kind {
                ExprKind::List { items, .. } => {
                    for item in items {
                        if let ExprKind::Tuple(fields) = &item.kind
                            && let [key, _] = fields.as_slice()
                            && let ExprKind::Atom(name) = &key.kind
                        {
                            keys.insert(name.clone());
                        }
                    }
                    return;
                }
                ExprKind::Block(items) if !items.is_empty() => expr = items.last().unwrap(),
                ExprKind::Case { clauses, .. } if clauses.len() == 1 => expr = &clauses[0].body,
                ExprKind::Call(id, args)
                    if self.functions.get(id).is_some_and(|f| f.native_keyword_put) =>
                {
                    if let [_, key, _] = args.as_slice()
                        && let ExprKind::Atom(name) = &key.kind
                    {
                        keys.insert(name.clone());
                    }
                    return;
                }
                ExprKind::Call(id, _) if seen.insert(id.clone()) => {
                    let Some(function) = self.functions.get(id) else {
                        return;
                    };
                    expr = &function.body;
                }
                _ => return,
            }
        }
    }
}
