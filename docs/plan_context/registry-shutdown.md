# Parallel Registry dispatch during shutdown

A failed callback can let the caller exit while another partition still
has a dispatch task in progress. Shutdown requests cancellation on all
workers. A task that has already started a poll can still read the Registry
table before it observes that request.

In the failing run the program exited successfully with the expected output,
but wrote an ETS table error to stderr. Instrumenting owner cleanup and
lookup showed the owner releasing the named table after shutdown began.
A sibling with cancellation pending then tried to read it on another worker.

During global shutdown the actor system keeps the tables until the last
child finishes. It releases their contents outside the task lock. On the
abort path the system retains them until teardown. During ordinary operation
the owner still releases its tables before monitors receive DOWN.

The regression in [actor_ets.rs](../../tests/m8/actor_ets.rs) forces owner
completion between publication and lookup. The old runtime returned
`UnknownTable`. The corrected runtime returned the stored row and removed
the table after shutdown. The ordinary monitor case passed on both versions.

Both runtime preferences passed the [parallel dispatch comparison](../../tests/project/registry-parallel.sh)
within the existing work budgets. An additional 128 single-worker runs and
1,024 runs each with two and four workers used an empty executable search
path. All matched the pinned Elixir output with empty stderr.
