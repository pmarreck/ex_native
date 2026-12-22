//! Joining lists preserves the first and last provider of a field.
//! Exclude a candidate only if another operand always supplies its key.
use super::super::sources::{Key, Side};
use super::{ExprKind, FunctionId, Source, Sources, Trace, TypedExpr};
use crate::analysis::mfa_apply::config_receiver::sources::Selection;
use std::collections::BTreeSet;

// Two operands can each have the largest reachable length. Account
// for both once, so recursive appends cannot grow summaries forever.
pub(super) fn list_bound(program: &crate::analysis::Program, mut largest: usize) -> usize {
    let mut appends = false;
    let mut prefixes = 0usize;
    let mut widest = 0usize;
    for function in program.functions.values() {
        // Several calls to the same constructor can extend one list
        // in a single expression. Count each site once, even in a loop.
        let mut added = 0usize;
        function.body.walk(&mut |e| match &e.kind {
            ExprKind::ListAppend(..) => appends = true,
            ExprKind::Call(id, _) | ExprKind::TailCall { target: id, .. }
                if !appends
                    && id.module == "ExNative.Native.EnumFinite"
                    && program
                        .functions
                        .get(id)
                        .is_some_and(|f| native_concat(id, f)) =>
            {
                appends = true
            }
            // A forwarding helper may reorder its arguments or call
            // another constructor. Bound its contribution by the largest
            // prefix in this program without walking the call graph again.
            ExprKind::Call(..) | ExprKind::TailCall { .. }
                if program.shapes.is_list_domain(e.ty) =>
            {
                added = added.saturating_add(1);
            }
            ExprKind::ConsVariants { items, tail, .. } if tail.ty.is_atom() => {
                largest = largest.max(items.len().saturating_add(1));
            }
            ExprKind::List { items, tail } => {
                largest = largest.max(items.len());
                if tail.is_some() && items.iter().all(|item| item.ty.is_atom()) {
                    appends = true;
                    widest = widest.max(items.len());
                    added = added.saturating_add(1);
                }
            }
            _ => (),
        });
        prefixes = prefixes.max(added);
    }
    if appends {
        largest.saturating_add(largest.max(prefixes.saturating_mul(widest)))
    } else {
        largest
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
        let mut function = self.functions.get(id)?;
        let mut frames = Vec::new();
        let mut seen = BTreeSet::new();
        let (left, right) = loop {
            let mut body = &function.body;
            let mut aliases = Vec::new();
            // Only a plain assignment preserves the whole value.
            while let ExprKind::Case {
                subjects,
                clauses,
                failure: crate::analysis::MatchFailure::Assignment(_),
                ..
            } = &body.kind
            {
                let ([value], [clause]) = (subjects.as_slice(), clauses.as_slice()) else {
                    return None;
                };
                let [(version, binding)] = clause.bindings.as_slice() else {
                    return None;
                };
                if !clause.checks.is_empty()
                    || !clause.guards.is_empty()
                    || !matches!(&binding.kind, ExprKind::CaseValue { subject: 0, steps } if steps.is_empty())
                {
                    return None;
                }
                aliases.push((*version, value));
                body = &clause.body;
            }
            // A cons expression has an implicit left operand containing
            // the elements before the bar. Resolve those in this frame.
            if let ExprKind::List {
                items,
                tail: Some(_),
            } = &body.kind
                && items.iter().all(|item| item.ty.is_atom())
            {
                frames.push((function, aliases, &[][..]));
                break (body, None);
            }
            if let Some(pair) = self.append_operands(body) {
                frames.push((function, aliases, &[][..]));
                break (pair.0, Some(pair.1));
            }
            let (target, inputs) = match &body.kind {
                ExprKind::Call(target, inputs)
                | ExprKind::TailCall {
                    target,
                    args: inputs,
                    ..
                } if !inputs.is_empty() && seen.insert(target) => (target, inputs),
                _ => return None,
            };
            frames.push((function, aliases, inputs.as_slice()));
            function = self.functions.get(target)?;
        };
        let supplied = |mut expr: &'a TypedExpr| {
            let mut slot = None;
            for (f, aliases, inputs) in frames.iter().rev() {
                if let Some(index) = slot {
                    expr = inputs.get(index)?;
                }
                for (key, value) in aliases.iter().rev() {
                    if matches!(expr.kind, ExprKind::Variable(v) if v == *key) {
                        expr = value;
                    }
                }
                let ExprKind::Variable(v) = expr.kind else {
                    return self.static_operand(expr).map(std::borrow::Cow::Owned);
                };
                slot = Some(f.params.iter().position(|(key, _)| *key == v)?);
            }
            args.get(slot?).map(std::borrow::Cow::Borrowed)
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
        let rows = operand(left)?;
        match right {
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
