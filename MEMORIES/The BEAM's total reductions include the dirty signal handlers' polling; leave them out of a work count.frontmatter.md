---
description: "erlang:statistics(exact_reductions) includes the reductions of the VM's dirty process signal handlers, which poll for as long as a process runs dirty with its main lock held, so a work count that must not vary with load subtracts them."
datetime: 2026-12-13T05:59:34-05:00 # EST
tags: [beam, erlang, elixir, otp, reductions, exact-reductions, work-budgets, flaky, dirty-scheduler, dirty-gc, signals, polling, measurement]
---
While a process runs on a dirty scheduler (a dirty NIF or BIF, or a garbage
collection: OTP collects on one once the young generation in use plus the
stack reaches 131,072 words, erl_gc.c), the processes started as
`erts_dirty_process_signal_handler:start/0` (three: normal, high and max
priority) take the signals sent to it. While the process holds its main
lock, `erts_internal:dirty_process_handle_signals/1` answers `more`, and
the handler retries and then sends itself the request anew
(OTP 28.5.0.8, erts_dirty_process_signal_handler.erl and
erl_proc_sig_queue.c). Its reductions grow with how long the dirty work
takes in wall time, which load and CPU sharing stretch.

ExNative's frontend counted 1.7 million reductions for one check, or 2.7
million in a loaded sandbox. Pinned to one CPU, 8 of 24 runs counted up
to 9.6% more; all of it was in the handlers (250 to 221,741 reductions),
and the rest agreed within 0.2%. The fix is frontend/work.exs: total less
the handlers', raising when none is found.

To find such a source: write every live process's reductions next to the
total, compare high and low runs, and confirm in OTP's source. Tracing
every process changed the timing enough to hide the effect; tracing only
the suspect's calls did not. To make the handlers busy on demand in a
control, send them ordinary messages: each takes every message (about
five reductions each) and ignores it.
