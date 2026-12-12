---
description: "A long-lived BEAM process with tens of millions of live words can full-sweep every couple of million words of allocation; trace its collections before tuning, and read peak RSS knowing the allocator caches freed segments."
datetime: 2026-12-11T22:46:34-05:00 # EST
tags: [beam, erlang, elixir, garbage-collection, gc, min-heap-size, heap, memory, rss, mseg, tracing, frontend, performance]
---

The frontend VM's main process holds tens of millions of live words.
From the default heap, after each full sweep the VM sized the young
generation at a small fraction of the live data, so under two million
words of allocation forced another full sweep of everything (140 to 160
per run). How much those sweeps copied varied from run to run and
decided the step's instructions, in modes up to 31% apart.
`Process.flag(:min_heap_size, 16_777_216)` in that process cut the work
5 to 30% and the wall time 13 to 25%; a larger project still kept two
modes 10% apart. Details: docs/plan_context/work-budgets.md, "The
frontend's main heap".

How to look before tuning:

- Trace one process's collections from a spawned tracer:
  `:erlang.trace(pid, true, [:garbage_collection, :monotonic_timestamp,
  {:tracer, tracer}])`. Each `gc_minor_start`/`gc_major_start`/`_end`
  message carries heap_size, heap_block_size, old_heap_size,
  old_heap_block_size and mbuf_size. A full sweep that starts with the
  young heap well under its block size was forced by something other than
  allocation. Instructions tracked the total words left live after full
  sweeps.
- With the plain `:timestamp` flag the timestamp is a
  `{mega, sec, micro}` tuple, not an integer: arithmetic on it crashes
  the tracer. If the traced process then waits for the tracer's reply,
  it waits forever, so give that `receive` an `after`.
- Call-tracing `code:purge/1` and `code:delete/1` in all processes with
  global patterns works for counting purges.

Reading memory: GNU time's peak RSS for that VM was 2.6 to 5.0 GB from
the same work, because the allocator's segment cache (`+MMmcs`, ten
segments by default) keeps freed heaps of hundreds of MB mapped. With
`+MMmcs 0` the peaks were 1.1 to 1.6 GB, but system time nearly doubled
and wall time rose 15 to 20%. Compare peaks only across runs with the
same cache setting, and several runs, since the cached amount varies.
