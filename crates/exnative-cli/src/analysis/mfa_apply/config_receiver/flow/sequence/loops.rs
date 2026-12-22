//! Reads in a comprehension can see the entry state, an earlier
//! iteration's writes, or a write made earlier in the current body.
use super::{Demand, Proof, TypedExpr};

impl Proof<'_> {
    pub(super) fn repeated(&mut self, body: &TypedExpr, mut after: Demand) -> Option<Demand> {
        if let Some(reads) = self.nested_reads(body) {
            after.add(reads);
            return Some(after);
        }
        // Keep the continuation for a loop that runs zero times.
        // A read before a store can observe the previous iteration.
        // Record the union of demands at each store until another
        // trip adds nothing. All fields and read sites come from
        // the finite program.
        loop {
            let previous = after.clone();
            after.add(self.visit(body, previous.clone())?);
            if after == previous {
                return Some(after);
            }
        }
    }
}
