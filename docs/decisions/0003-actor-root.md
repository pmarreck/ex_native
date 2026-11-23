# 3. Run the application under an explicit root actor

The selected entry point runs as the application root. While its supervision tree serves requests, the root stays alive and observes the supervisor's terminal transition. Root return or uncaught failure initiates shutdown. Exit successfully after normal supported shutdown and use a nonzero exit status for uncaught root failure or failed shutdown. A monotonic deadline bounds the runtime's wait. A nonyielding native task can outlive a cancellation request and requires a process-level escalation policy.

The [BEAM reference example](../../examples/root-lifecycle.exs) starts a supervised worker, waits for the worker's readiness message, handles a shutdown request, and awaits the supervisor's terminal notification before returning. Run it in the pinned development shell with `elixir examples/root-lifecycle.exs`. M0 checks its output under Elixir. M8 must demonstrate the lifecycle with generated native actor code.
