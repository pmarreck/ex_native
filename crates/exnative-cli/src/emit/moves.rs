//! Moves instead of clones for values that have no use left.
//!
//! The generated code clones a variable at every use. For reference counted
//! values such as binaries and maps that keeps a second owner alive, so a
//! following update has to copy instead of changing the value in place. A loop
//! that adds to a value then takes quadratic time.
//!
//! One pass over a function, from its end to its start, finds what is needed
//! later on each path, and from that:
//!
//! * The last read of a variable on its path moves it. Only one branch of a
//!   `case`, `cond` or `receive` runs, so each has its own last read. A self
//!   tail call assigns every parameter before the next iteration.
//! * A function clause without guards moves a parameter into the binding that
//!   takes all of it. The clause has passed its checks by then.
//! * Any other clause clones its bindings out of its subject, and drops the
//!   subject before its body if the body only needs the bindings.
//! * A reduction assigns its accumulator with every update, so the accumulator
//!   is like a variable that the update sets.
//!
//! A variable moves only in the region of code that binds it. Loops, and
//! expressions that may emit a Rust closure, are regions of their own. A
//! mistake here cannot change a value: Rust rejects a use after a move.

use super::case::changes_parameter;
use crate::analysis::{CaseClause, ExprKind, MatchFailure, Type, TypedExpr};
use crate::shapes::Shapes;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// A variable, or None for the accumulator of the innermost reduction.
type Place = Option<u32>;
type Live = BTreeSet<Place>;

/// What a clause does with its subjects, by their index.
#[derive(Default)]
pub(super) struct ClauseMoves {
    /// The parameters that move into a binding.
    into_bindings: BTreeMap<usize, String>,
    /// The subjects that end before the body.
    pub(super) released: Vec<usize>,
}

/// What moves in a function. Expressions and clauses count by their address,
/// as the program does not change while its code is emitted.
#[derive(Default)]
struct Moves {
    reads: HashSet<usize>,
    clauses: HashMap<usize, ClauseMoves>,
}

thread_local! {
    static MOVES: RefCell<Moves> = RefCell::default();
    // The parameters that the bindings of the current clause move.
    static SUBJECTS: RefCell<BTreeMap<usize, String>> = const { RefCell::new(BTreeMap::new()) };
}

fn address<T>(node: &T) -> usize {
    std::ptr::from_ref(node) as usize
}

/// Holds what moves in a function until dropped.
pub(super) struct FunctionScope(Moves);

impl FunctionScope {
    pub(super) fn enter(shapes: &Shapes, body: &TypedExpr, parameters: &[(u32, Type)]) -> Self {
        let mut pass = Pass {
            shapes,
            moves: Moves::default(),
            moved: HashSet::new(),
            regions: HashMap::new(),
            region: 0,
            last_region: 0,
            pinned: Vec::new(),
        };
        for &(parameter, _) in parameters {
            pass.regions.insert(Some(parameter), 0);
        }
        pass.walk(body, &mut Live::new());
        Self(MOVES.with(|moves| moves.replace(pass.moves)))
    }
}

impl Drop for FunctionScope {
    fn drop(&mut self) {
        MOVES.with(|moves| moves.replace(std::mem::take(&mut self.0)));
    }
}

/// Whether this read of a variable or an accumulator takes the value.
pub(super) fn is_moved(read: &TypedExpr) -> bool {
    MOVES.with(|moves| moves.borrow().reads.contains(&address(read)))
}

pub(super) fn subject_move(subject: usize) -> Option<String> {
    SUBJECTS.with(|subjects| subjects.borrow().get(&subject).cloned())
}

/// The subjects that a clause ends before its body.
pub(super) fn released(clause: &CaseClause) -> Vec<usize> {
    MOVES.with(|moves| {
        let moves = moves.borrow();
        let clause = moves.clauses.get(&address(clause));
        clause.map_or_else(Vec::new, |clause| clause.released.clone())
    })
}

/// Lets the bindings of a clause move its parameters until dropped.
pub(super) struct BindingScope(BTreeMap<usize, String>);

impl BindingScope {
    pub(super) fn enter(clause: Option<&CaseClause>) -> Self {
        let subjects = clause.and_then(|clause| {
            MOVES.with(|moves| {
                let moves = moves.borrow();
                let clause = moves.clauses.get(&address(clause))?;
                Some(clause.into_bindings.clone())
            })
        });
        Self(SUBJECTS.with(|current| current.replace(subjects.unwrap_or_default())))
    }
}

impl Drop for BindingScope {
    fn drop(&mut self) {
        SUBJECTS.with(|subjects| subjects.replace(std::mem::take(&mut self.0)));
    }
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
                    live.append(&mut taken);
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
                    live.append(&mut taken);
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
                let needed = live.contains(&None);
                self.in_region(|pass| {
                    pass.regions.insert(None, pass.region);
                    live.insert(None);
                    pass.walk(body, live);
                });
                live.remove(&None);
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
                live.remove(&None);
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
                live.append(&mut taken);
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
            ExprKind::Call(..)
            | ExprKind::TailCall { .. }
            | ExprKind::Block(_)
            | ExprKind::Tuple(_)
            | ExprKind::List { .. }
            | ExprKind::ListAppend(..)
            | ExprKind::MapPut { .. }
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
                let needed = live.remove(&Some(binding));
                let region = self.regions.insert(Some(binding), self.region);
                (binding, needed, region)
            })
            .collect();
        step(self, live);
        for (binding, needed, region) in hidden.into_iter().rev() {
            if needed {
                live.insert(Some(binding));
            } else {
                live.remove(&Some(binding));
            }
            match region {
                Some(region) => self.regions.insert(Some(binding), region),
                None => self.regions.remove(&Some(binding)),
            };
        }
    }

    fn body(&mut self, clause: &CaseClause, live: &mut Live) {
        let bindings = clause.bindings.iter().map(|(binding, _)| *binding);
        self.within(bindings, live, |pass, live| pass.walk(&clause.body, live));
    }

    /// What a clause reads before its body. It may still fail after that, so
    /// nothing moves.
    fn head(&mut self, clause: &CaseClause, live: &mut Live) {
        let bindings = clause.bindings.iter().map(|(binding, _)| *binding);
        self.within(bindings, live, |pass, live| {
            pass.apart(&clause.guards, live);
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
        let after = live.clone();
        for clause in clauses {
            let mut taken = after.clone();
            let keeps_subjects =
                reads_temporary(&clause.body) || changes_parameter(subjects, clause);
            if keeps_subjects {
                self.with_pinned(&borrowed, |pass| pass.body(clause, &mut taken));
            } else {
                self.body(clause, &mut taken);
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
            self.moves.clauses.insert(
                address(clause),
                ClauseMoves {
                    into_bindings,
                    released,
                },
            );
            self.head(clause, &mut taken);
            live.append(&mut taken);
        }
        self.with_pinned(&borrowed, |pass| pass.in_order(subjects, live));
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
                    && !needed.contains(&Some(*binding))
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

/// Whether a case borrows its subject from something else, so that it does not
/// own it.
pub(super) fn is_borrowed_in_place(subject: &TypedExpr) -> bool {
    matches!(
        subject.kind,
        ExprKind::Variable(_)
            | ExprKind::CaseValue { .. }
            | ExprKind::ActorMessage
            | ExprKind::ForItem { .. }
    )
}

/// The variables that more than one of these expressions reads.
fn shared_reads(items: &[&TypedExpr]) -> Vec<Place> {
    let mut seen = Live::new();
    let mut shared = Vec::new();
    for item in items {
        let mut reads = Live::new();
        item.walk(&mut |expr| match expr.kind {
            ExprKind::Variable(binding) => {
                reads.insert(Some(binding));
            }
            ExprKind::ForAccumulator => {
                reads.insert(None);
            }
            _ => {}
        });
        for place in reads {
            if !seen.insert(place) {
                shared.push(place);
            }
        }
    }
    shared
}

/// An exhaustive variable assignment owns its subject. Nothing in its body
/// reads the temporary subject once that binding has been made.
pub(super) fn simple_assignment<'a>(
    shapes: &Shapes,
    expr: &'a TypedExpr,
) -> Option<(&'a TypedExpr, &'a CaseClause, u32)> {
    let ExprKind::Case {
        subjects,
        clauses,
        exhaustive: true,
        failure: MatchFailure::Assignment(_),
        ..
    } = &expr.kind
    else {
        return None;
    };
    let [subject] = subjects.as_slice() else {
        return None;
    };
    let [clause] = clauses.as_slice() else {
        return None;
    };
    let [(binding, value)] = clause.bindings.as_slice() else {
        return None;
    };
    if !clause.checks.is_empty()
        || !clause.guards.is_empty()
        || !shapes.same_repr(expr.ty, clause.body.ty)
        || !shapes.same_repr(subject.ty, value.ty)
        || !matches!(&value.kind, ExprKind::CaseValue { subject: 0, steps } if steps.is_empty())
        || reads_temporary(&clause.body)
    {
        return None;
    }
    Some((subject, clause, *binding))
}

fn reads_temporary(expr: &TypedExpr) -> bool {
    match &expr.kind {
        ExprKind::CaseValue { .. } => true,
        ExprKind::Case { subjects, .. } => subjects.iter().any(reads_temporary),
        _ => expr.children().any(reads_temporary),
    }
}

/// The parameters that a function clause may move into its binding.
fn movable_subjects(
    clause: &CaseClause,
    subjects: &[TypedExpr],
    failure: &MatchFailure,
) -> BTreeMap<usize, String> {
    let mut moves = BTreeMap::new();
    if !matches!(failure, MatchFailure::Function(..)) || !clause.guards.is_empty() {
        return moves;
    }
    for (index, subject) in subjects.iter().enumerate() {
        let ExprKind::Variable(parameter) = subject.kind else {
            continue;
        };
        let mut readers = 0;
        let mut plain = 0;
        for (_, value) in &clause.bindings {
            value.walk(&mut |expr| {
                if let ExprKind::CaseValue { subject, steps } = &expr.kind
                    && *subject == index
                {
                    readers += 1;
                    plain += usize::from(steps.is_empty());
                }
            });
        }
        // The checks read the subject too, but they have all run by now.
        if readers == 1 && plain == 1 {
            moves.insert(index, format!("v{parameter}"));
        }
    }
    moves
}

#[cfg(test)]
mod tests;
