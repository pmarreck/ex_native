//! The pass over a function from its end to its start (see the parent module).

use super::fields::{Live, field_read, overwrite, place_of, replaced_in_subject};
use super::subjects::{bound_field, movable_subjects, shared_reads};
use super::{
    ClauseMoves, Field, Moves, Place, Vacated, address, is_borrowed_in_place, reads_temporary,
    simple_assignment,
};
use crate::analysis::{
    CaseClause, ExprKind, MatchFailure, MatchStep, ReplacementOrigin, Type, TypedExpr,
};
use crate::emit::case::changes_parameter;
use crate::shapes::Shapes;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Finds what moves in a function.
pub(super) fn follow(shapes: &Shapes, body: &TypedExpr, parameters: &[(u32, Type)]) -> Moves {
    let mut pass = Pass {
        shapes,
        moves: Moves::default(),
        moved: HashSet::new(),
        regions: HashMap::new(),
        region: 0,
        last_region: 0,
        pinned: Vec::new(),
        unread: Vec::new(),
    };
    for &(parameter, _) in parameters {
        pass.regions.insert(Some(parameter), 0);
    }
    let mut live = Live::default();
    pass.walk(body, &mut live);
    pass.moves.unread = parameters
        .iter()
        .map(|&(parameter, _)| parameter)
        .filter(|&parameter| !live.contains(Some(parameter)))
        .collect();
    pass.moves
}

struct Pass<'a> {
    shapes: &'a Shapes,
    moves: Moves,
    /// The bindings with a read that takes them.
    moved: HashSet<u32>,
    /// The region that binds each variable.
    regions: HashMap<Place, usize>,
    region: usize,
    last_region: usize,
    /// Variables that something still borrows.
    pinned: Vec<Place>,
    /// The bindings of the current clause that nothing has read so far.
    unread: Vec<u32>,
}

impl Pass<'_> {
    fn is_movable(&self, place: Place) -> bool {
        self.regions.get(&place) == Some(&self.region) && !self.pinned.contains(&place)
    }

    fn read(&mut self, expr: &TypedExpr, place: Place, live: &mut Live) {
        if live.insert(place) && self.is_movable(place) {
            self.moves.reads.insert(address(expr));
            self.moved.extend(place);
        }
    }

    /// Runs a step in a new region, which may run many times or in a closure.
    fn in_region(&mut self, step: impl FnOnce(&mut Self)) {
        let outer = self.region;
        self.last_region += 1;
        self.region = self.last_region;
        step(self);
        self.region = outer;
    }

    /// The same for code that may still update the accumulator in place.
    fn in_loop(&mut self, step: impl FnOnce(&mut Self)) {
        let accumulator = self.regions.get(&None).copied();
        let follows = accumulator == Some(self.region);
        self.in_region(|pass| {
            if follows {
                pass.regions.insert(None, pass.region);
            }
            step(pass);
        });
        if let Some(region) = accumulator {
            self.regions.insert(None, region);
        }
    }

    fn with_pinned(&mut self, places: &[Place], step: impl FnOnce(&mut Self)) {
        let count = self.pinned.len();
        self.pinned.extend_from_slice(places);
        step(self);
        self.pinned.truncate(count);
    }

    /// Expressions that all run once and in order. Each leaves an owned value.
    fn in_order<'e>(
        &mut self,
        items: impl IntoIterator<Item = &'e TypedExpr, IntoIter: DoubleEndedIterator>,
        live: &mut Live,
    ) {
        for item in items.into_iter().rev() {
            self.walk(item, live);
        }
    }

    /// Expressions that nothing is known about, except what they read.
    fn apart<'e>(&mut self, items: impl IntoIterator<Item = &'e TypedExpr>, live: &mut Live) {
        self.in_region(|pass| {
            for item in items {
                pass.walk(item, live);
            }
        });
    }

    /// Follows an expression from its end to its start. `live` has what is
    /// needed after it, and then what is needed before it.
    fn walk(&mut self, expr: &TypedExpr, live: &mut Live) {
        if self.field(expr, live) || self.update(expr, live) {
            return;
        }
        match &expr.kind {
            ExprKind::Variable(binding) => self.read(expr, Some(*binding), live),
            ExprKind::ForAccumulator => self.read(expr, None, live),
            ExprKind::Case {
                subjects,
                clauses,
                failure,
                ..
            } => {
                if let Some((subject, clause, binding)) = simple_assignment(self.shapes, expr) {
                    self.within([binding], live, |pass, live| pass.walk(&clause.body, live));
                    self.walk(subject, live);
                } else {
                    self.case(subjects, clauses, failure, live);
                }
            }
            ExprKind::Cond(clauses) => {
                let after = live.clone();
                for (condition, body) in clauses.iter().rev() {
                    let mut taken = after.clone();
                    self.walk(body, &mut taken);
                    live.append(&taken);
                    self.apart([condition], live);
                }
            }
            ExprKind::ActorReceive { matcher, after, .. } => {
                let ExprKind::Case { clauses, .. } = &matcher.kind else {
                    unreachable!("a receive matches with a case");
                };
                let end = live.clone();
                if let Some((_, body)) = after {
                    self.walk(body, live);
                }
                for clause in clauses {
                    let mut taken = end.clone();
                    self.body(clause, &mut taken);
                    self.head(clause, &mut taken);
                    let moves = ClauseMoves {
                        unread: std::mem::take(&mut self.unread),
                        ..ClauseMoves::default()
                    };
                    self.moves.clauses.insert(address(clause), moves);
                    live.append(&taken);
                }
                if let Some((duration, _)) = after {
                    self.apart([&**duration], live);
                }
            }
            ExprKind::ForReduce {
                source,
                initial,
                body,
                ..
            } => {
                let region = self.regions.get(&None).copied();
                let needed = live.contains(None);
                self.in_region(|pass| {
                    pass.regions.insert(None, pass.region);
                    live.insert(None);
                    pass.walk(body, live);
                });
                live.remove(None);
                match region {
                    Some(region) => self.regions.insert(None, region),
                    None => self.regions.remove(&None),
                };
                if needed {
                    live.insert(None);
                }
                self.in_order([&**source, &**initial], live);
            }
            ExprKind::ForUpdate { value, .. } => {
                live.remove(None);
                self.walk(value, live);
            }
            ExprKind::ForLoop { source, body, .. } => {
                // The next iteration needs the accumulator.
                live.insert(None);
                self.in_loop(|pass| {
                    let measure = expr.children().filter(|child| {
                        address(*child) != address(&**source) && address(*child) != address(&**body)
                    });
                    pass.walk(body, live);
                    pass.apart(measure, live);
                });
                self.walk(source, live);
            }
            ExprKind::ForFilter { condition, body } => {
                let mut taken = live.clone();
                self.walk(body, &mut taken);
                live.append(&taken);
                self.walk(condition, live);
            }
            ExprKind::MapUpdateSame {
                arguments,
                update,
                missing,
                path_len,
            } if *path_len > 0 => {
                self.apart([&**update, &**missing], live);
                self.in_order(arguments.iter(), live);
            }
            ExprKind::MapReplace(replacement) => {
                let [key, value, map] = &replacement.operands;
                let operands = if replacement.origin == ReplacementOrigin::Syntax {
                    [map, key, value]
                } else {
                    [key, value, map]
                };
                self.in_order(operands, live);
            }
            ExprKind::Call(..)
            | ExprKind::TailCall { .. }
            | ExprKind::Block(_)
            | ExprKind::Tuple(_)
            | ExprKind::List { .. }
            | ExprKind::ListAppend(..)
            | ExprKind::MapPut { .. }
            | ExprKind::TupleSet { .. }
            | ExprKind::Project { .. }
            | ExprKind::MapField { .. }
            | ExprKind::BitBuild(_)
            | ExprKind::ForEnumerable { .. } => {
                let children: Vec<_> = expr.children().collect();
                self.in_order(children, live);
            }
            // These may borrow an operand while they evaluate another.
            ExprKind::MapGet { .. }
            | ExprKind::MapGetRequired { .. }
            | ExprKind::IntegerBinary(..)
            | ExprKind::ListLength { .. }
            | ExprKind::Maps { .. } => {
                let children: Vec<_> = expr.children().collect();
                let shared = shared_reads(&children);
                self.with_pinned(&shared, |pass| pass.in_order(children, live));
            }
            _ => self.apart(expr.children(), live),
        }
    }

    /// Runs a step where some variables are bound. Code that the compiler put
    /// in place of a call may give one the number of a variable outside, which
    /// is then hidden, but may still be needed later.
    fn within(
        &mut self,
        bindings: impl IntoIterator<Item = u32>,
        live: &mut Live,
        step: impl FnOnce(&mut Self, &mut Live),
    ) {
        let hidden: Vec<_> = bindings
            .into_iter()
            .map(|binding| {
                let needed = live.remove(Some(binding));
                let region = self.regions.insert(Some(binding), self.region);
                (binding, needed, region)
            })
            .collect();
        step(self, live);
        for (binding, needed, region) in hidden.into_iter().rev() {
            live.remove(Some(binding));
            if let Some(unneeded) = needed {
                live.insert_without(Some(binding), unneeded);
            }
            match region {
                Some(region) => self.regions.insert(Some(binding), region),
                None => self.regions.remove(&Some(binding)),
            };
        }
    }

    /// Follows the body of a clause. Returns the fields that it does not need of
    /// the bindings.
    fn body(&mut self, clause: &CaseClause, live: &mut Live) -> Vec<(u32, Field)> {
        let bindings = clause.bindings.iter().map(|(binding, _)| *binding);
        let mut unneeded = Vec::new();
        self.within(bindings.clone(), live, |pass, live| {
            pass.walk(&clause.body, live);
            pass.unread = bindings.clone().collect();
            pass.unread.retain(|&binding| !live.contains(Some(binding)));
            for binding in bindings {
                let fields = live.unneeded(Some(binding));
                unneeded.extend(fields.into_iter().map(|field| (binding, field)));
            }
        });
        unneeded
    }

    /// A read of a field of a variable that needs no more than the field, or that
    /// gives it up.
    fn field(&mut self, expr: &TypedExpr, live: &mut Live) -> bool {
        let Some((value, field)) = field_read(expr) else {
            return false;
        };
        let Some(place) = place_of(value) else {
            return false;
        };
        let unneeded = live.unneeded(place);
        if unneeded.contains(&field) {
            if !self.is_movable(place) {
                return false;
            }
            live.need_field(place, &field);
            self.moves.changed.extend(place);
            let ty = value.ty;
            self.moves
                .vacated
                .insert(address(expr), Vacated { place, ty, field });
            return true;
        }
        // Later code needs this field anyway.
        !unneeded.is_empty()
    }

    /// An update of a variable that nothing needs after it.
    fn update(&mut self, expr: &TypedExpr, live: &mut Live) -> bool {
        let Some(update) = overwrite(expr) else {
            return false;
        };
        let Some(place) = place_of(update.base) else {
            return false;
        };
        if live.contains(place) || !self.is_movable(place) {
            return false;
        }
        self.moves.late_bases.insert(address(expr));
        self.read(update.base, place, live);
        live.insert_without(place, BTreeSet::from([update.field]));
        self.in_order(update.operands, live);
        true
    }

    /// The same for a case that has a variable as a subject, and only updates it.
    fn updated_subject(
        &self,
        subjects: &[TypedExpr],
        clauses: &[CaseClause],
        live: &Live,
    ) -> Option<(usize, Place, BTreeSet<Field>)> {
        let [clause] = clauses else {
            return None;
        };
        if !clause.checks.is_empty() || !clause.guards.is_empty() || !clause.bindings.is_empty() {
            return None;
        }
        subjects.iter().enumerate().find_map(|(index, subject)| {
            let place = place_of(subject)?;
            let names = subjects
                .iter()
                .filter(|other| place_of(other) == Some(place));
            if place.is_none()
                || live.contains(place)
                || !self.is_movable(place)
                || names.count() != 1
            {
                return None;
            }
            Some((index, place, replaced_in_subject(&clause.body, index)?))
        })
    }

    /// What a clause reads before its body. It may still fail after that, so
    /// nothing moves.
    fn head(&mut self, clause: &CaseClause, live: &mut Live) {
        let bindings = clause.bindings.iter().map(|(binding, _)| *binding);
        self.within(bindings, live, |pass, live| {
            // A guard can have clauses of its own.
            let unread = std::mem::take(&mut pass.unread);
            pass.apart(&clause.guards, live);
            pass.unread = unread;
            pass.unread.retain(|&binding| !live.contains(Some(binding)));
        });
        self.apart(clause.bindings.iter().map(|(_, value)| value), live);
        for check in &clause.checks {
            self.apart(check.expressions(), live);
        }
    }

    fn case(
        &mut self,
        subjects: &[TypedExpr],
        clauses: &[CaseClause],
        failure: &MatchFailure,
        live: &mut Live,
    ) {
        // The clauses borrow these in place.
        let borrowed: Vec<Place> = subjects
            .iter()
            .filter_map(|subject| match subject.kind {
                ExprKind::Variable(binding) => Some(Some(binding)),
                _ => None,
            })
            .collect();
        let updated = self.updated_subject(subjects, clauses, live);
        let after = live.clone();
        for clause in clauses {
            let mut taken = after.clone();
            let keeps_subjects =
                reads_temporary(&clause.body) || changes_parameter(subjects, clause);
            let mut unneeded = Vec::new();
            if keeps_subjects {
                self.with_pinned(&borrowed, |pass| {
                    pass.body(clause, &mut taken);
                });
            } else {
                unneeded = self.body(clause, &mut taken);
            }
            let vacated = self.taken_fields(subjects, clause, &unneeded);
            if !keeps_subjects {
                self.move_map_values(clause);
            }
            let into_bindings = movable_subjects(clause, subjects, failure);
            let released = if keeps_subjects {
                Vec::new()
            } else {
                (0..subjects.len())
                    .filter(|index| {
                        !into_bindings.contains_key(index)
                            && self.ends_with_head(&subjects[*index], *index, clause, &taken)
                    })
                    .collect()
            };
            self.head(clause, &mut taken);
            let moves = ClauseMoves {
                into_bindings,
                released,
                vacated,
                unread: std::mem::take(&mut self.unread),
            };
            self.moves.clauses.insert(address(clause), moves);
            live.append(&taken);
        }
        if let (Some((index, place, fields)), Some(clause)) = (updated, clauses.first()) {
            self.moves.late_subjects.insert(address(clause), index);
            live.insert_without(place, fields);
            let others: Vec<_> = borrowed
                .into_iter()
                .filter(|other| *other != place)
                .collect();
            let subjects = subjects
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != index)
                .map(|(_, subject)| subject)
                .collect::<Vec<_>>();
            self.with_pinned(&others, |pass| pass.in_order(subjects, live));
            return;
        }
        self.with_pinned(&borrowed, |pass| pass.in_order(subjects, live));
    }

    /// Checks leave some values of a map in a variable of their own. The binding
    /// that reads one can move it, if no other does.
    fn move_map_values(&mut self, clause: &CaseClause) {
        let mut readers: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (_, value) in &clause.bindings {
            value.walk(&mut |expr| {
                if let ExprKind::CaseValue { steps, .. } = &expr.kind {
                    for step in steps {
                        if let MatchStep::OwnedMapValue(id) = step {
                            let is_whole = steps.len() == 1;
                            let reader = if is_whole { address(expr) } else { 0 };
                            readers.entry(*id).or_default().push(reader);
                        }
                    }
                }
            });
        }
        for readers in readers.into_values() {
            if let [reader] = readers.as_slice()
                && *reader != 0
            {
                self.moves.reads.insert(*reader);
            }
        }
    }

    /// The fields that a binding takes out of a subject, where another one has all
    /// of it and does not need them.
    fn taken_fields(
        &mut self,
        subjects: &[TypedExpr],
        clause: &CaseClause,
        unneeded: &[(u32, Field)],
    ) -> Vec<Vacated> {
        let mut vacated = Vec::new();
        for (whole, field) in unneeded {
            let Some((_, value)) = clause.bindings.iter().find(|(binding, _)| binding == whole)
            else {
                continue;
            };
            let ExprKind::CaseValue { subject, steps } = &value.kind else {
                continue;
            };
            let is_taken = clause.bindings.iter().any(|(part, value)| {
                self.moved.contains(part)
                    && matches!(&value.kind, ExprKind::CaseValue { subject: from, steps }
                        if from == subject
                            && bound_field(self.shapes, subjects[*from].ty, clause, steps).as_ref() == Some(field))
            });
            if steps.is_empty() && is_taken {
                self.moves.changed.insert(*whole);
                vacated.push(Vacated {
                    place: Some(*whole),
                    ty: value.ty,
                    field: field.clone(),
                });
            }
        }
        vacated
    }

    /// Whether a clause should drop a subject before its body: the body takes a
    /// part of it, and nothing needs the rest.
    fn ends_with_head(
        &self,
        subject: &TypedExpr,
        index: usize,
        clause: &CaseClause,
        needed: &Live,
    ) -> bool {
        let is_owned = match &subject.kind {
            ExprKind::Variable(binding) => {
                self.is_movable(Some(*binding))
                    && !needed.contains(Some(*binding))
                    // A binding of the same number hides it.
                    && clause.bindings.iter().all(|(inner, _)| inner != binding)
            }
            _ => !is_borrowed_in_place(subject),
        };
        is_owned && clause.bindings.iter().any(|(binding, value)| {
            self.moved.contains(binding)
                && matches!(
                    value.ty,
                    Type::Binary | Type::BinaryList | Type::Bitstring | Type::Shape(_)
                )
                && matches!(&value.kind, ExprKind::CaseValue { subject, .. } if *subject == index)
        })
    }
}
