# 2. Represent source failures in the compiler's control flow

Carry source outcomes as a closed family of normal return, raise, throw, and exit. Lower handlers and `after` to explicit control-flow edges. A guard failure rejects the current candidate. A tail transfer can bypass a caller only after analysis shows that the callee's exit cannot bypass a pending handler or observable cleanup.

Use a typed outcome where source failures cross Rust function boundaries. Native builds can use `panic=abort` because language failures use the outcome representation. Actor builds require unwind support and task joins that observe and classify Rust panics. An uncaught source failure is an actor exit or an application diagnostic according to the selected target. This decision is pending compiler implementation and differential tests for exception class, ordering, and cleanup.
