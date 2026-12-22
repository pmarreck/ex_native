# OTP behaviours in actor builds

A Phoenix server is a tree of OTP processes: the application controller
starts each application's supervision tree, and endpoints, PubSub,
registries, telemetry pollers, HTTP acceptors, and LiveView sessions are
`gen_server` processes or supervisors. The actor-target Phoenix probe, after
r420, stops at the first of them: `Application.ensure_all_started/2` calls
the application controller through `gen_server:call/3`, which has no
definition in actor builds. A program that calls `GenServer.start_link/3`
directly stops the same way.

## Why gen_server has no definition

Library capture translates OTP's Erlang modules through Core Erlang and
keeps a module external when translation fails. Probing the behaviour
modules with the frontend's translator (Elixir 1.20.5, OTP 28):

| Module | Translation |
|---|---|
| `application_controller` | 135 definitions |
| `sys` | 66 definitions |
| `gen_server` | fails: Core Erlang primop `recv_peek_message` |
| `proc_lib` | fails: Core Erlang primop `recv_peek_message` |
| `gen` | fails: unsupported `receive` clause |
| `supervisor` | fails: unsupported `receive` clause |
| `gen_statem` | fails: Core Erlang primop `raw_raise` |

Core Erlang lowers some `receive` expressions into a loop of message
primops (`recv_peek_message`, `recv_next`, `remove_message`,
`recv_wait_timeout`, `timeout`) instead of a `receive` node, notably the
reference-matching receives that `gen:call/4` uses for replies.

## Options

1. **Compile OTP's own modules.** Teach the Erlang translator to rebuild
   `receive` from the primop loops and to translate `raw_raise`, then
   compile `gen_server`, `gen`, `proc_lib`, and `supervisor` with the actor
   backend. Behaviour then matches OTP by construction: call timeouts and
   monitors, `handle_continue`, hibernation, `sys` messages, `proc_lib`
   crash reports, `$ancestors` and `$callers`. The backend must specialize
   the callback module, which reaches the loop through `proc_lib` spawn
   argument lists and process state, and type a mailbox that carries any
   message the callback module handles. The receive translation helps
   every other translated OTP and dependency module that receives
   messages, such as HTTP acceptors.
2. **A runtime gen_server**, as the actor runtime already implements
   supervisors in Rust: the compiler lowers `GenServer.start_link/3`,
   `call/3`, `cast/2`, and `reply/2` with a literal callback module to a
   generated loop that dispatches typed messages to the callbacks. Less
   work for the common path, but every OTP detail Phoenix relies on, from
   timeouts to `sys` and crash report formats, has to be reimplemented and
   kept in step with OTP.
3. **An Elixir-source gen_server** compiled by the compiler itself from
   actor primitives. Its fidelity cost is the same as option 2's, with the
   protocol written in Elixir instead of Rust.

## Decision

Option 2, by the owner's choice (2026-11-27), for a working Phoenix
sooner at the cost of small differences. The compiler lowers `GenServer`
calls with a literal callback module to a generated loop over the
callbacks, with a runtime helper like the native supervisor's; OTP's
`gen_server` module is not compiled.

The owner affirmed the Rust runtime choice on 2026-12-02. The milestone
runs an application that reads `config/runtime.exs`, starts its declared
dependencies and a supervisor, and exchanges requests with a GenServer.
The same application on pinned BEAM checks observable lifecycle behavior.
The supervisor must replace a crashed server and preserve service from an
unaffected sibling. Synchronize the failure and restart checks through
messages. Require complete zero-original-code evidence for the selected
native fixture and document the cooperative scheduler and native fault
boundaries.

The acceptance cases come from the pinned Elixir and OTP suites. The
GenServer fixtures distinguish duplicate names, rejected or ignored init,
lost and late replies, and ordered shutdown. The supervision fixtures
observe startup rollback and a one-for-one replacement. Application
startup checks dependency order and rollback of applications started by
the current attempt. Synchronization comes from messages sent before the
test advances to its next step. [Elixir GenServer tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/gen_server_test.exs)
· [OTP GenServer tests](https://github.com/erlang/otp/blob/OTP-28.5.0.8/lib/stdlib/test/gen_server_SUITE.erl)
· [OTP Supervisor tests](https://github.com/erlang/otp/blob/OTP-28.5.0.8/lib/stdlib/test/supervisor_SUITE.erl)
· [OTP application tests](https://github.com/erlang/otp/blob/OTP-28.5.0.8/lib/kernel/test/application_SUITE.erl)

Actor process dictionaries and runtime configuration passed the 2026-12-02
full test suite. The same dictionary key is used independently by the root
and two children across receive boundaries. Runtime configuration runs
before the actor entry, and the children see the resulting application
environment. The runtime time-unit and invalid process flag regressions
cover terminal failures. The invalid process flag fixture checks that the
monitor and trapped link receive the same terminal reason and that the
child has exited. The native actor fixtures run with one and two workers
against pinned BEAM.

Option 1 is also ruled out by [decision 0010](../decisions/0010-independent-implementation.md),
which forbids compiling original Elixir or Erlang code. "Copied by hand"
means each behaviour is written again from Elixir's and OTP's
documentation and test suites, with their source read only for
optimization ideas, and each gets its own differential test against BEAM,
pinned to the OTP version, since nothing makes the native version follow
when OTP changes. In order:

1. `start_link/2,3` and `start/2,3` block until `init/1` returns;
   `{:ok, state}` with an optional timeout, `:hibernate`, or
   `{:continue, term}`, `:ignore`, and `{:stop, reason}`; the `:name`
   option and `{:error, {:already_started, pid}}`.
2. `call/2,3` monitors the server and exits the caller with
   `{:noproc, ...}`, `{reason, ...}`, or `{:timeout, ...}`, each carrying
   `{GenServer, :call, [server, request, timeout]}`; `cast/2`;
   `reply/2`; the `handle_call/3`, `handle_cast/2`, and `handle_info/2`
   return shapes; `handle_continue/2`; and timeouts delivered as
   `:timeout` to `handle_info/2`.
3. `stop/1,2,3` and `{:stop, ...}` returns, `terminate/2` on stop and on
   exit signals when trapping exits, and the Logger crash report text.
4. Supervision: GenServer child specifications under the native
   supervisor.
5. Starting applications: application specifications read from the
   `.app` files at compile time, callback modules started in dependency
   order through `Application.ensure_all_started/1,2`. The supervised
   application scope uses the default and explicit `:temporary` modes.
   The standalone startup fixture passed both configurations of the full
   2026-12-02 suite. It checks reverse-order rollback and retention of an
   already running dependency, with the callback and argument preserved in
   the failure result. The `:permanent` and `:transient` modes remain in
   PLAN.

Remaining gaps include additional system requests, format_status/1,
$ancestors and $callers, distributed multi_call and abcast.

The supervised application fixture starts a dependency and two GenServers.
It parks the replacement in `init/1` until the unaffected sibling answers
the next request. After release, the replacement reports the configured
limit of 17 and a fresh job counter. The provenance check covers those
callbacks, both application start functions, and the runtime loader. It
also compiles a variant with an actual stock `Kernel.if/2` expansion and
requires the evidence to identify that expansion in the configuration
script. [Supervised application check](../../tests/project/supervised-otp.sh)

The public GenServer checks use pinned BEAM to compare names, startup
results, mailbox order, typed call exits, continuations, timeouts, and
termination. The crash-report comparison uses the server name, reason,
last message and state. Both the actor runtime's ordinary lifetime rules
and its process-wide native fault boundary apply to callbacks.
[Public GenServer checks](../../tests/project/gen-server.sh) · [Runtime compatibility](../compatibility.md#genserver)

The r484 suite completed on 2026-12-02 at 13:33 EST in 1,608 seconds.
All 74 Nix checks and five host checks passed. Both compiler configurations
compared the fixtures against Elixir 1.20.5 and OTP 28.5.0.8 with one and two
native workers. The application report measured zero original definitions,
zero original macro expansions, and zero unmeasured functions. The
configuration control attributed one stock expansion to the generated
script.

The receive translation done first is kept for third-party Erlang
dependencies that receive messages, until ExNative's own Erlang frontend
replaces the translator.

## Supervised native job runners

The owner identified CPU-intensive jobs delegated by an OTP application as
a use case on 2026-12-02. The job runner uses a BEAM-owned port and an OTP
supervisor to observe and recover from a native executable exit. Opaque ETF
references identify concurrent callers. The worker runs one CPU job at a
time. The [prime job benchmark](../benchmarks/README.md#supervised-prime-job)
records warmed round-trip performance against the same BEAM function.

The Rust example uses a `no_std` Cargo crate packaged as an object archive
and called through the existing C ABI. The pinned BEAM NIF probe confirms
the VM symbols and term handling that a NIF needs. The compatibility
decision is to qualify the plain C ABI for native library interop and use
BEAM to host existing NIFs. [Interoperability checks](../compatibility.md#c-interoperability)

## Original recommendation


Option 1. It is the specification rather than an imitation of it, its
first step (receive translation) is needed for translated Erlang code in
general, and progress is measurable the way the native Erlang oracle
measures native compilation. The first step is translating the primop
receive loops, checked against BEAM with the translation oracle.

## Local gen_server clients and callbacks

On 2026-12-17 the independent actor compiler gained Erlang client calls
alongside the Elixir interface. Both use the same mailbox, monitors and
callback dispatch. The Erlang source reader preserves behavior attributes
and expands the predefined module atom at each `?MODULE` site. No OTP
module is loaded to compile or run these programs.

- [Erlang counter](../../tests/project/gen-server/otp_counter.erl) starts
  itself in Erlang. Elixir reads the result of an Erlang cast through a
  manual reply. Erlang reads the result of the next Elixir cast. The
  [mixed project check](../../tests/m0/independent-erlang-functions.sh)
  compares all three worker counts to a separate Mix run and checks the
  expected output and compiler provenance.
- [Local clients](../../tests/project/gen-server/interop.ex) exercise a
  server using `use GenServer`. The checks cover duplicate names,
  registration order, lookup after timeout argument evaluation,
  implicit and explicit call timeouts, manual replies and stop errors.
  Erlang preserves the original call arity. A stop on self reports
  `sys:terminate/3` with the resolved PID. The Elixir wrapper reports
  its own module and operation.
- A request to a dead PID or absent name must fail even when the
  requested stop reason is `noproc`. The runtime distinguishes failed
  delivery from a live server exiting with the requested reason while
  holding the monitor lock. The [mailbox tests](../../tests/m8/gen_server_call.rs)
  also check that an ordinary monitor still reports a missing PID.

Additional startup options, distributed registration,
general system messages, generated error reports and supervisor child
options still need independent coverage. The existing crash report
comparison covers the explicit named service in the lifecycle fixture.

### Callback failures

The Rust compiler follows the functions reached from server callbacks
when inferring the exception and stack types available to monitors.
A synchronous request can observe a failure from work ahead of it in
the mailbox. The compiler carries the same exception types to the call
site and repeats analysis when those types change.

A caught call exit can occur inside another exception, for example
when a handler calls Logger while its callback is running. The compiler
tracks the call frames that reappear inside exception terms. These sites
can reuse the recursive monitor reason while retaining any newly
discovered callback layouts. Other calls keep their own failure frames.

The [handler lifecycle](../../tests/project/logger-handler-lifecycle.sh)
and [standard device](../../tests/project/logger-standard-device.sh)
checks exercise this path with one, two and four actor workers. The
[inspection fixture](../../tests/m0/independent-capture.ex) also checks
captured function names and maps with different key sets. A known
insertion or merge can preserve the absence of a struct tag without
claiming that any particular field is present.

The [crash tests](../../tests/project/gen-server/monitored.ex) start
real actors and check the public error terms for a missing handler, a
failed match, a helper raising ArgumentError and a cast raising
RuntimeError. A failed match reaches the caller and its independent
monitor as `{:badmatch, :bad}`. Both extract and print the failed value.
Analysis keeps the error tag so this binding excludes values from other
exits such as `{:nocatch, term}`. A raised exception retains its struct.
The check compares the first callback or helper frame with pinned OTP.
It checks the native report's name, exception text and state separately.
The report format and complete stack still differ from those of the VM.

OTP treats a throw escaping a callback as its return value. The
[Elixir test](../../tests/project/gen-server/monitored.ex) exercises this
during initialization, a continuation, a cast, an ordinary message and
calls. It follows a throw through a helper, catches another inside the
callback and checks a manual reply followed by a continuation. A thrown
stop reaches a monitor as a normal exit. An invalid result retains the
value in `{:bad_return_value, value}` on startup, on a call and in the
monitor notification. The [Erlang server](../../tests/project/gen-server/otp_counter.erl)
throws a reply and changes its state. A subsequent call reads that state.

The same program also sends an unmatched message to a live server.
OTP supplies the arguments to the failing function in the first stack
frame for a function clause error. The monitor checks the message and
the state after initialization. For explicit raises, the first frame
contains the arity. The test prints that integer in the other crash
cases. Keeping both cases in one program catches a type inference
failure where arbitrary mailbox values leaked into the arity.

A second failed match binds the unknown value without an atom pattern.
The Erlang client and the monitor must each recover `:unexpected`.
When several tuple shapes reach a pattern, analysis checks all the
fields before combining them. This prevents a different exit reason
from changing which values the monitor can inspect.

### Startup timeouts

The [startup timeout check](../../tests/project/gen-server/init-timeout.ex)
blocks the initializer on a message that nobody sends. Both interfaces
return the timeout error even when the initializer traps exits. The
caller can reuse the name immediately. The test checks option evaluation
order, duplicate names, invalid delays and an unlimited start.

The [mailbox test](../../tests/m8/gen_server_call.rs) synchronizes with a
linked child after registration and leaves it pending outside the mailbox.
Cancellation detaches the link and kills the child. The caller sees its
monitor notification and can no longer find the child by name. This tests
cancellation at an asynchronous suspension point. Synchronous native work
that never yields still cannot be preempted.

### Child specifications

The [supervised startup comparison](../../tests/project/gen-server/children.ex)
mixes a bare module, a custom callback with a tuple pattern and a GenServer
with an overridden ID. The reference program prints the input expressions
and the registration name before running the callback in the caller. The
custom start function receives 42 after the callback transforms 41. The
last child blocks in initialization. Its timeout must name the overridden
ID and roll back the already registered first child.

Static analysis reads the policy and start target from the lowered function.
The emitted code runs the callback once and retains the actual start argument
for restarts. A callback with several possible results needs agreement on
the policy and target before this optimization can apply.

The [restart comparison](../../tests/project/gen-server/supervised-restart.ex)
checks zero, two and three startup arguments. The three arguments have
different types. The zero-argument callback still runs. The permanent
server sends a ready message from each initializer, so the parent can
stop the two successive processes without guessing when they started.
Only one child_spec message appears, even though the PID changes. The
second stop exceeds the restart limit and shuts down the supervisor.

### System state queries

OTP 28.5.0.8 sends a system message to the server. The server answers
with its current state in an ok tuple. The client unwraps that tuple.
The default wait follows gen:call/3 (5,000 ms). Only explicitly supplied
timeouts appear in the arguments of a failed sys:get_state call.

The [state query comparison](../../tests/project/gen-server/system-state.ex)
checks a cast followed by a read, an ordinary message that has the same
atom as the command, and calls to missing and current processes. A second
cast waits for a release message. The client sends that release only after
a zero-timeout query fails. The following successful query proves the
server processed both requests before the caller checks for leaked replies.

The [layout comparison](../../tests/project/gen-server/system-wide.ex)
reads two local servers through one helper. One switches from an integer
to a tuple and the other keeps a map. System messages resume the active
receive timeout and leave callback state intact.

### Suspending a server

The [suspension comparison](../../tests/project/gen-server/system-pause.ex)
suspends a counter twice. A cast adds one and a message doubles the value.
A state query still returns 20. A single resume lets those messages run
in order, yielding 42. Resuming again succeeds. The final stop terminates
the suspended process and frees the registration. This checks both forms
of the commands without sleeps or a second queue. The application
controller retains its existing environment mutation queue.

The [mixed client check](../../tests/m0/independent-erlang-functions.sh)
also compiles the [Erlang counter](../../tests/project/gen-server/otp_counter.erl)
with calls to sys:suspend/1, sys:get_state/2 and sys:resume/2. An Elixir
cast waits while the counter is suspended. The Erlang read sees 9 and
the Elixir read after resume sees 14. The generated application must
report the four system adapters and no original library code.

### System request timeouts

The [timeout comparison](../../tests/project/gen-server/system-timeout.ex)
distinguishes the gen:call argument check from the receive limit. A
negative timeout or a value other than an integer or infinity fails with
function_clause before lookup. A nonnegative integer above 4,294,967,295
passes that check. A missing registration still reports noproc. With a
live server the request goes out before receive raises timeout_value.
The suspended server answers the next state request. Its earlier reply
is observable in the mailbox, unlike a normal timed-out request.
The comparison checks delivery and the error reason. ExNative uses its
own reference representation and does not reproduce the OTP alias term
or the complete stack of gen:call/4.

### Replacing a suspended server’s state

The system message carries the function. The server invokes it inside a
protected call. A successful result becomes both the reply and the state.
Throw, exit and error leave the old state intact. The caller raises the
tagged callback failure. A transport failure instead puts the original
request tuple, including the function, in the operation field of the
sys call frame.

The independent project comparisons check process identity, pending cast
order, named and captured functions, suspension, a missing name and all
three exception classes. One comparison uses a valid state shaped exactly
like a callback failure. The outer ok or error tag determines its meaning.
The native type analysis still considers all reachable server layouts
when specializing the function.

The mixed counter now performs a second suspension after the ordinary
call sequence. Erlang captures a delta of 7 in an anonymous function
passed to sys:replace_state/3. Both the Erlang reply and the Elixir
state query must report 23 before the server resumes.

Two additional replacement comparisons cover changes of layout. An
ordinary cast switches an integer state to nil before an identity update.
A second update returns a tuple and a third reads it back. The timeout
comparison blocks inside the server's state function until the caller
releases it. A timeout of zero must therefore return to the caller before
the server can reply. The update still commits and the caller's mailbox
stays empty after a later query confirms completion.

A nonfunction and a function of the wrong arity reach the destination
before they fail. The server returns a badfun or badarity reason inside
the same callback failure as an explicit error. The caller can invoke
the function recovered from a badarity reason, including its captures.
A missing destination still exits with noproc.

### Restart policy from child_spec/1

When every branch chooses a supported restart policy, the compiler
extracts the policy and the startup argument list from a single result
of child_spec/1. The one_for_all comparison stops a sibling twice.
A temporary worker starts once and a permanent worker starts twice.
Both runs print the policy selection exactly once. The sibling starts
after the conditional worker, so the observations need no sleeps.

### Process identity in function contracts

A receive loop can declare pid() as its result and reference() as the
type of the tag it waits for. The Rust expander and contract checker
preserve the distinction even inside a tuple. The positive comparison
skips an unrelated message before the recursive receive. Compiler tests
reject swapped arguments and an incorrect nested return. A native
program that reaches either actor type still gets a typespec diagnostic.

### System termination

A system termination request carries the exit reason. The server replies
before calling terminate/2, even when suspended. The comparison queues a
cast on each side of suspension. Only the first reaches the state seen by
terminate/2. The caller waits for the acknowledgment before releasing the
callback, then checks the same shutdown reason in the monitor message.
The missing target and self-call cases check the complete argument lists.
Broad recursive actor exit unions can still prevent inspection, so the
test matches the exact reason in both messages.

The shutdown comparison chooses both policies in one child specification.
A monitor installed before the supervisor receives its parent exit
distinguishes an immediate kill from a shutdown signal. The two graceful
cases use a finite delay and infinity. A branch outside the supported
domain still prevents compilation.

### Bound supervisor children

A local binding can supply a literal list to a direct supervisor call
or its assignment. The frontend saves effects at the binding and retains
the list for ordinary reads. A comparison uses the same list twice.
It observes each input once and each child_spec/1 invocation twice.
The source report distinguishes a module in a pair or a start tuple
from an equal atom used as input. The explicit tuple comparison also
passes the function name through a separate parameter.

A nested call can also consume a list bound by an enclosing block.
The conditional comparison evaluates two map values in source order
before the branch and invokes child_spec only on the path that starts
a supervisor. The supervisor call is the subject of a case.

### Branch-specific child policies

The compiler checks each returning clause of child_spec/1. The child ID
and startup arity must agree. Startup argument types are
joined by position. When policies differ, the callback must explicitly
provide the varying keys in each result. The supervisor reads those keys
from the same callback result as the arguments. Effects still occur once.

In supervised-clauses the temporary child starts once and the permanent
child starts twice after a sibling exits. Both runs use the same bound
child list shape. The Rust check also changes the second clause to name
an undefined function, change the ID or supply an invalid restart policy. Neither case can
silently use the first clause.

The finite shutdown range currently ends at 4,294,967,295 ms. OTP
28.5 accepts larger values at startup. A 5,000,000,000 ms probe stopped
the supervisor during the first one_for_all restart with a timeout_value
exit and a stack beginning in supervisor.shutdown/1. Reproducing that
exit still requires the supervisor error frames. Until then both
literal and varying policies reject an oversized delay at compile time.
Checks exercise both sides of the boundary and the varying implicit
shutdown defaults of supervisor and worker children.

The supervised-targets program chooses different modules and functions
in the two clauses. The analyzer checks each exact pair for a public
function and records only those pairs in the startup dispatch. The
supervisor saves the chosen pair alongside the arguments. The permanent
branch invokes AlternativeStart twice with one call to child_spec/1.
The temporary branch invokes the other function once.

Startup aliases retain their location and module atom through analysis.
The reachability report joins the selected startup tuple back to its
first argument in the original file. In supervised-targets the first
AlternativeStart alias is a receiver. The same spelling inside a callback
that no supervisor uses, and as ordinary tuple data, stays a value.

### Lookup by process identity

GenServer.whereis/1 returns a PID unchanged, even after it exits. An
atom or a name on the local node goes through Process.whereis/1.
A remote name and node remain a pair. The lookup comparison starts a
named Erlang server, calls the resolved PID through GenServer and checks
the difference between nil and Erlang's undefined after the stop.
This preserves a remote tuple without providing distributed transport.

### Starting a monitored server

The Erlang start_monitor/3 and /4 calls install a monitor before the
child can run. The caller gets the PID and reference together. A server
that stops in handle_continue/2 immediately after initialization still
delivers its actual exit reason. A failed start waits for process cleanup
and consumes only the DOWN for that start. The start-monitor comparison
keeps an earlier server's DOWN in the mailbox across a rejected start
and a timed out start, checks name release, and checks for stray messages.

For a literal {:via, directory, key} passed to GenServer.whereis/1, the
directory receives whereis_name(key). A missing entry returns nil.
Any other non-PID response raises CaseClauseError with the returned term.
The directory can be a forwarded module parameter. The source role
test distinguishes the receiver from an ordinary occurrence of the
same atom and checks a user-defined GenServer.whereis/1 separately.

Registry lookup can reach a generator before the first ETS row layout
is known. When every clause of the generator source raises, the compiler
retains the source and skips the unreachable iteration. Subsequent
passes can infer the list when the registration rows become known.
The generator-failure comparison also checks nested generators, the
collection seed before the source, and the reduction seed after it.

Registry.whereis_name/1 looks up a live owner for a unique key and
returns :undefined on a miss. GenServer.whereis maps the miss to nil.
The server-registry comparison uses two partitions, queries before the
first registration and after removal, and checks the messages from
unknown and duplicate registries.

A local variable can save a via tuple and pass it through another
binding before lookup. The compiler retains the module or directory
parameter by variable version. It reads the key from the original
tuple, preserving the effects of key construction exactly once.
The saved-directory comparison covers copying, rebinding to a PID,
Registry lookup and a second tuple that stays ordinary data.

GenServer.call and :gen_server.call accept literal and locally saved via
names. The directory receives the lookup after the request and timeout
expressions run. A missing entry and a dead PID both exit with noproc
and the original name. Elixir includes the default timeout and Erlang
keeps the caller's arity. Check the distinction between a lookup that
exits before GenServer handles the call and one that exits inside the
Erlang call. The latter wraps the failure with the caller's arguments.
The directory-errors check also asserts the leading callback frame for
a raised ArgumentError. Complete OTP stack equivalence is still open.

The packet tests send explicit $gen_cast and $gen_call tuples directly
to a local server. The call uses {pid, reference}. No library call is
needed to infer the reply layout. The mixed test sends a cast through
each path. A manual :gen_server.reply using make_ref delivers an ordinary
message. A revocable call alias still stops receiving replies on timeout.
The runtime reserves the low bit of a local reference for that distinction
so the identity survives copies and ETS storage without keeping retired
monitors. Additional wire tags and dynamically constructed packets remain
open.

A via cast invokes the directory's send/2 callback with a $gen_cast
packet. The caller sees :ok even if the directory exits. Registry.send
returns the message on delivery and raises badarg for a missing key.
The registered-server fixture registers itself in init/1 and handles
calls and casts from both client APIs. Registration before init/1
is a separate operation.

For stops through a via directory, Elixir retains the original name,
reason and timeout on failure. Erlang returns a bare noproc exit for a
missing name and identifies sys.terminate with the resolved PID on a
self-stop. The directory-stop comparison checks each and waits for
successful stops to finish before checking process liveness.

Registry.register_name accepts two- and three-field names owned by the
calling process. A unique key returns :no for a second claim, while
duplicate registries retain each entry. Registry.unregister_name drops
the caller's entries for either name shape. The owner comparison checks
the stored value and the default nil as well as both sets of return codes.

### Registration before initialization

The named fixture supplies a saved via tuple, an Elixir name option and
an Erlang registration. The caller checks the owner after evaluating
arguments and before spawning. The child claims the name before init/1.
Ignored and rejected starts unregister before the caller can reuse the
name. The monitored restart reports its own reference and exit reason.
The directory owns cleanup after a successful start or an external kill.

The claims fixture forces a conflict by returning different lookup
results in the parent and child. It checks a second lookup after :no,
including a disappearing owner, without waiting on a race. The caller
receives the actual owner term even for a non-PID result. The unavailable
fixture covers a directory that exits from the initial lookup. In that
case no owner exists for the compiler to project and no child starts.

### Broadcasting on a standalone node

Elixir and Erlang abcast/2 use the local node. Explicit node lists
deliver once per local occurrence. Each send precedes a state query
from the same process. Empty lists, disconnected names and a missing
local process still return :abcast. No peer connection is attempted.

The standalone multi_call/2, /3 and /4 paths dispatch all requests
before receiving. A server in multi-together withholds its first reply
until it gets the second call. The runtime associates each monitor
reference with its position, consumes replies in arrival order and builds
both lists in caller order. Missing names, disconnected nodes, crashes
and timed-out calls go into the unavailable list. A late reply to a
timed-out call does not reach the caller.

The mailbox test exhausts the reference counter on the second request.
It covers an earlier reply arriving before cancellation and one after
cancellation, preserving an unrelated queued reply. Removing cleanup
fails the pending monitor assertion. The multi-wait program compares
invalid timeout arguments and the timer range above 32 bits. Cross-node
distribution remains open.

The pinned OTP clock has nanosecond units. The difference between its
start and end times is 9,223,372,035,000 milliseconds. A relative timer
adds its delay to the current tick rounded up to a millisecond. The
clock starts at program startup. The compiler's unit test supplies
elapsed times of zero, one nanosecond, one millisecond and one
millisecond plus a nanosecond, checking both sides of the last legal
deadline without relying on scheduling.

The multi-wait and relative-timers programs check multi_call/4,
start_timer/3 and send_after/3. Both 9,223,372,035,001 and
9,223,372,036,854 milliseconds fit the old static limit. The pinned VM
rejected them. Both programs now agree with the VM on one, two and
four workers, including acceptance of 9,000,000,000,000 milliseconds.
The process timers are canceled immediately. A missing server lets
the multi-call finish without waiting for the timer to expire.

### Supervisor waits at the receive boundary

The largest finite receive timeout is 4294967295 ms. A larger nonnegative
shutdown policy is valid. The supervisor monitors the child and sends
shutdown before entering the receive that fails with timeout_value.
The supervised-wide fixture compares both sides of the boundary through a
computed policy, including the first frame at supervisor.erl line 1568
in OTP 28.5.0.8. The negative control still rejects a negative wait.

In supervised-rollback, a later child rejects startup. The supervisor
unlinks from its parent and returns the timeout error from cleanup.
In supervised-recovery, one_for_all stops children in reverse order.
The first child in the list receives the linked failure, while the child
with the invalid wait has already received shutdown. All three programs
match the separate reference with one, two and four workers. The reference
disables the variable crash log for these tests only. Further stack
frames and log text still need comparison.

### Request collections

The Erlang gen_server request collection functions run as independently
compiled source. The request-ids test compares empty and populated
collections, equal labels on distinct reference keys, preservation of
the original collection, and conversion to a list without assuming
enumeration order. It checks badarg on a duplicate ID, a non-reference
key, and invalid collection arguments to each operation. A request ID
need not be a live monitor for any of these operations.

### Reply aliases in call packets

An explicit call can supply a reference or an improper list with a
reference tail. The callback sees the caller's original tag. A head
of :alias routes the reply through the process alias, so a demonitor
can revoke it. An ordinary list head sends the tagged reply to the PID.
The tagged-reply program also checks an atom tag and an invalid caller.

The alias-packets test covers synchronous calls to the same server,
a reply returned by the callback, an explicit GenServer.reply and a
reply returned with a stop. It revokes one alias before dispatch and
checks for leaks after the final response. The mixed-reply test keeps
a pending caller in the state, using both tag layouts at the same
GenServer.reply site. Each test matches OTP with one, two and four workers.

### Single asynchronous requests

The compiled helpers implement send_request, wait_response,
receive_response and check_response. The async-client fixture uses a
synchronous call to prove the server has saved the caller before testing
each timeout. It checks the late response on a retained monitor and its
absence after cancellation. The server also returns a raw message for
check_response. The same program covers an unregistered name, a server
that stops without replying and a dead PID.

The async-names fixture checks missing node-qualified destinations,
including the difference between noproc and nodedown. It compares an
expired absolute deadline, a poll with an arbitrary ID and invalid
arguments. An integer outside the receive range raises badarg.
A floating-point zero reaches OTP's receive and raises timeout_value.
Both programs match OTP with one, two and four workers.

### Monitoring the calling process

OTP returns a fresh reference when monitoring the current process.
It installs neither a monitor nor an alias. The check exercises a PID,
a registered name and a node-qualified name, including each of the
three alias modes. The old runtime accepted delivery and reported
an active monitor. Now every demonitor with info returns false and
nothing reaches the mailbox. A missing local name reports noproc in a
DOWN with the original object. A remote name on this standalone node
raises badarg. These results match OTP with one, two and four workers.

### Selecting from a request collection

The async-group program queues an unrelated reply ahead of two requests.
Each collection operation selects only member IDs. With deletion disabled
the original map survives unchanged. With deletion enabled only the
selected key disappears. Empty collections return no_request after
timeout validation. Invalid arguments to the collection APIs distinguish
function_clause from badarg.

The async-cancel program holds two calls in a separate process. It sends
a third response before acknowledging the barrier. Once cancellation
finishes, it sends both late replies and acknowledges a second barrier.
Neither late reply is visible. The earlier response is still available
and the mailbox is empty after consuming it. All three programs match
pinned OTP with one, two and four workers.

### Asynchronous via lookups

A saved directory name and a literal name use the same whereis_name/1
callback. A missing name reports noproc with the original tuple. An exit
from the callback reports that reason with the tuple, including in a
labeled collection. A stale PID reports noproc with the PID. The async-via
program matches pinned OTP with one, two and four workers. Reachability
marks all four directory arguments as receivers and leaves the same alias
in an ordinary equality test unmarked. Dynamic directory selection and
distributed registration still need coverage.

### Standalone global registrations

The actor runtime has a separate global name index for programs that
use it. It encodes keys with exact term equality. Under the process
table lock it checks for both duplicate keys and duplicate owners and
removes registrations before exit notifications. The default OTP policy
rejects a second name for one PID. The runtime does not reproduce the
logger message for that error or distributed conflict resolution.

The global-keys program compares local and global registrations of the
same atom, exact integer and float list keys, idempotent unregister,
owner death, dead PID registration and invalid owner errors. The
unmodified compiler rejected global.register_name/2. The new program
matches pinned OTP with one, two and four workers.

### Global server addresses

The compiler routes literal and locally saved global addresses through
the registration and directory callbacks. It evaluates a saved key once
and reports the original global tuple on failure. The global-service
program checks registration during init, ignored initialization, duplicate
starts, both client APIs, labeled requests and monitored shutdown.
The global-send program compares delivery, the returned PID and the
missing name exit. The global-forward program exercises lookup and
asynchronous requests through a function parameter. The earlier
implementation raised FunctionClauseError on the first forwarded lookup.
All three match pinned OTP with one, two and four workers.

A function argument can hide the tag from the source pass. The runtime
clauses for whereis and send_request check global names before the
generic node-qualified form. Cover forwarded synchronous operations
and startup next. Global here refers to the OTP namespace on a
standalone node. No network replication is involved.

The mixed Erlang project previously required the compiler to reject a
global start. Its positive case now starts the Erlang counter under that
name, checks ownership and reads the state by name, then verifies release
after stopping it. The negative case rejects an unknown registration tag.

The mixed-monitor program chooses a dead PID and a missing local name
at runtime in one loop. Each DOWN includes the original target, with
the alias revoked. It matches pinned OTP at all three worker counts.
The mailbox unit test also checks the monitor table before attempting
to remove any self reference. All references are distinct and none
delivers an alias message.

### Forwarded pairs in synchronous requests

A single function can receive a PID, a local name, a global pair or a
node-qualified pair. The actor backend tests the tag at runtime. A global
key equal to node() stays in the global namespace. The timeout expression
can unregister that key before the lookup. On a disconnected node, call
and system requests preserve the host in their exit reason. Erlang stop
exits with that reason directly. Elixir stop raises badarg. A stop
directed at the calling process records its PID in the sys frame.

On an invalid node argument the Erlang call wrapper exits with a
function_clause reason. The invalid-address program compares the first
frame's module, function and location against OTP 28.5.0.8. The native
frame carries arity 2 in place of the arguments including OTP's internal
function. Complete argument and caller frames remain open.

The earlier compiler rejected a forwarded pair in GenServer.cast/2.
An early implementation also emitted an invalid Rust type for the
self-stop frame when the possible reasons included a tuple. All four
address programs now match the pinned run with one, two and four
workers, as do the self-monitor and wide supervisor timeout controls.

### Same-named callback modules

With both Worker and :Worker available, the latter used to run the
former’s init and handle_call callbacks. The callback-identity comparison
starts one server through each API, crosses the APIs for calls and stops,
and passes the other module atom as data. The dispatch-identity comparison
checks both spawn/3 and Registry.dispatch/3. Each originally selected
the wrong function for the raw atom. With the same key selection as
direct calls, both programs matched pinned Elixir on one, two and four
workers.

### Supervised module identity

The supervised-identity comparison used to stop at a duplicate child ID
because Child and :Child selected the same child_spec/1. Select each
callback and startup function by the original atom. The comparison
checks the two callbacks and an explicit startup tuple, then observes
linked shutdown. It matched pinned Elixir on one, two and four workers.

### Missing initialization callback

Starting :Worker when only Worker was defined used to initialize Worker.
Select a helper for an absent callback, keeping the invocation in the
child after registration. The missing-initializer comparison exercises
linked GenServer.start_link and unlinked :gen_server.start with different
arguments. It matched the four frames on pinned OTP with one, two and
four workers. The three caller positions come from gen_server.erl
(init_it/2 and init_it/6) and proc_lib.erl (init_p_do_apply/3). The
comparison suppresses VM logging and checks the returned stack.

### Explicit supervisor termination

Supervisor.stop/1 through /3 now delegate to GenServer.stop. The
supervisor consumes a termination request alongside linked exits and
continues to process these requests when a restart fails. An ordinary
stop waits for DOWN. The supervisor-stop comparison checks a registered
supervisor, a linked child trapping exits, the released name and a
custom shutdown tuple. The linked exit carries the requested reason.

The supervisor-terminate comparison keeps a child in terminate/2 until
the caller releases it. Its shutdown policy is infinity. The caller
receives the :sys.terminate reply while both processes are still alive.
This is the order in the pinned sys.erl, where gen:reply precedes
system_terminate. Both comparisons matched on one, two and four workers.

### Registered casts and ordinary messages

The routing-identity comparison declares :Worker before Worker. It
starts named servers through the two APIs, casts through the opposite
API and reads state through a call after each change. The same sender
then sends ordinary messages and checks the handle_info state with
another call. Pinned Elixir and the independent program agreed on both
states and both stops with one, two and four workers.

### Supervisor initialization order

The supervisor runtime accepts a one-shot initializer. It claims a
registered name before invoking the initializer, in the new supervisor.
List-based starts still prepare child specifications and settings in
the caller, then transfer those values at initialization. The supervised
identity, explicit stop and system termination programs matched pinned
Elixir on one, two and four workers.

Module starts call the compiled init/1 after registration. A second
attempt at the same name skips the callback. The caller sees :ignore
only after the old registration has gone. A returned child specification
selects its public start function by exact arity and captures the evaluated
argument values for restarts. The startup tuple can contain arguments
with different layouts. A missing arity fails analysis even when an
overload exists.

The supervisor-init, supervisor-empty and supervisor-arguments comparisons
matched pinned Elixir with one, two and four workers. The source role
check distinguishes the ordinary tree atom from both module arguments.
The supervisor also accepts distinct child layouts from the same list.
Each map retains the startup function and the argument positions for
that function. Dispatch on the actual returned element in list order.
Check the IDs in that order before starting any children.

The supervisor-multiple comparison starts two workers through different
arities of start_link. The supervisor-rollback comparison checks that
a refusal by the second child stops the first and releases the name.
It also checks that a duplicate ID causes no child to start. Both
programs matched pinned Elixir on one, two and four actor workers.

### Initializer exceptions

Startup can return an error before the first request reaches a server.
Collect reachable failures separately for each compiled init/1 and
include their payloads in its startup result. Use the same exception and
source frame layouts as the process exit signal. Keep explicit exit
terms intact. A throw remains a callback return.

The initializer-errors program compares linked, unlinked and monitored
starts. A helper raises a RuntimeError. The caller checks its message
and the module, function and arity of the first frame, then immediately
checks the released name. A second clause exits with a tuple. Pinned
Elixir and the independent actor program agreed on one, two and four
workers. The oracle disables timestamped crash logs for this comparison.

The startup-exits comparison exercises the transfer path without a
raise. Both a monitored start and a linked start preserve the helper's
shutdown tuple. An exhaustive catch inside init/1 consumes a different
exit. The caller checks the registered name and stops the server normally. The independent
program matched the pinned runtime with one, two and four workers.

The GenServer project fixtures compile with the default branch checks.
The startup and action tests explicitly handle unknown modes and check
the returned error. Both programs matched pinned Elixir with one, two
and four actor workers. Other compatibility fixtures can still use the
opt-in setting for Elixir's implicit branches.

### Supervisor failures and defaults

The defaults for a bare OTP map are one_for_one, one restart in five
seconds and no automatic shutdown. Supervisor.init/2 supplies its own
Elixir defaults first. Wrong atom or integer values are returned in
the corresponding supervisor_data error. Large positive restart counts
and periods saturate at the native counter limit. Negative periods keep
their original arbitrary-precision value in the error.

The five supervisor comparisons for validation, defaults, duplicate IDs,
refusal and exceptions matched pinned Elixir on one, two and four actor
workers. They distinguish invalid flags from a duplicate child name,
a failed child and an initializer exception. Significant children,
simple_one_for_one and arbitrary flag value types remain outside this
implementation.

A single compiled initializer can select :ignore or a plan at runtime.
The supervisor-optional program starts the same module twice with
different inputs. Both callbacks observe their own registered PID.
After :ignore the first PID is dead and the name is free. The second
start succeeds and the caller stops it. The comparison matched pinned
Elixir with one, two and four actor workers.

### Erlang supervisor startup

The two-argument Erlang API accepts a module and initialization term.
The three-argument form takes the registration first. This path supports
literal local names except nil. The supervisor-erlang program starts
WorkerTree with its name registered and :WorkerTree without registration.
It checks registration during init, suppresses the second callback on a
duplicate name and stops both processes through :gen_server. The module
passed as data retains its atom identity without a receiver role. Pinned
Elixir and the independent program agreed with one, two and four workers.

### Forwarding registration names

When a function passes a name to a startup API, track the parameter separately
from module parameters. Preserve the registration protocol and directory
while specializing the key as ordinary data. The forwarded-names program
checks separate local and global registrations, duplicate startup and cleanup.
The forwarded-directories program passes two providers through local copies
and checks key evaluation. Its reachability check distinguishes an ordinary
alias value from the two directory receivers. Both programs matched pinned
Elixir on one, two and four actor workers.

### Previously verified server behavior

The Rust compiler runs local servers written in either language. Startup failures preserve exception frames and explicit exit terms. A local catch can recover and finish initialization. An unavailable init callback returns an undef stack through GenServer and :gen_server. Same-named raw and Elixir modules select distinct callbacks through both startup APIs, registered casts, ordinary messages, process spawning and Registry dispatch. GenServer.whereis handles PIDs and registered names, including node-qualified names. GenServer and :gen_server expose distinct required and optional callback lists to the evaluator, runtime calls and captures. Actor contracts now distinguish pid() and reference(), including recursive receive loops. Direct $gen_call packets with a PID and a reference or an alias tag, and $gen_cast packets, invoke local callbacks. Immediate, deferred and stop replies respect alias revocation. A pending caller may have either tag shape. Mixed client and callback tests cover registration, replies, failures and stops under one, two and four workers. GenServer.whereis resolves local names and literal and locally saved :via tuples with a directory callback, including Registry.whereis_name for unique keys. Calls through those names preserve the original arguments on failure. Casts use the directory send callback. Both stop APIs also resolve via names. The Erlang request collection functions preserve reference keys and reject duplicate IDs. Single asynchronous requests from Erlang support PIDs and local and node-qualified names. A wait timeout preserves the monitor. A receive timeout revokes it. Self monitors allocate a fresh reference without installing a monitor or an alias, including through registered and node-qualified local names. Request collections support labeled sends, selective response checks, retention and deletion, and revocation on timeout. Asynchronous requests resolve literal and saved via names. The standalone global registry supports register_name, whereis_name and unregister_name with exact term keys. Literal and saved global addresses support GenServer startup, calls, casts, asynchronous requests and stops. Forwarded global and node-qualified addresses work for lookup, calls, casts, asynchronous requests, state queries and stops.

### Forwarded client addresses

A function parameter can acquire a known directory after syntax lowering.
Route those calls through the same directory functions as literal addresses,
projecting the key once. The forwarded-client program used to compile and
then raise FunctionClauseError on lookup. It now resolves the server, applies
both cast APIs, calls through both interfaces, receives a request reply,
stops the server and observes cleanup. The forwarded-missing program checks
key evaluation and the original names, arities and timeouts on failure.
Both matched pinned Elixir with one, two and four workers. The same live
client sequence also matched with a global registration.

### Runtime directory choice

The directory-choice and inline-choice programs use the same key with two
providers. One returns the current process and the other reports an absent
name. A branch selects the directory while the call site stays the same.
Both cases match the pinned output on one, two and four workers, including
one key evaluation per call. Dispatch tests exact runtime atom values.
Widened module inventories cannot establish an exhaustive set of choices.

### Choosing a registration directory at runtime

Two startup programs switch the same local and Erlang call sites between
two directory modules and reuse the same key. Both programs ran with one,
two and four actor workers and matched pinned Elixir. The runtime-directory
program prints each operand with timeout before name. The directory-casts
program reverses those options and sends an increment through each provider
before reading state. The Erlang startup evaluates the name before the
initialization argument. Both programs verify cleanup with direct global
lookups. The reachability checks below also verify the branch aliases.

### Source roles for conditional directories

The directory-roles program uses the same two aliases in a key, a logged
value, the two results of a case expression and an unrelated tuple. Only the
two case results are receivers. The compiler follows a copy of the binding,
checks both source positions against resolved atoms, and waits for the
forwarding graph to confirm that the tuple reaches a client operation.
The directory-choice and directory-casts checks also cover if expressions.

### Monitored directory registrations

The directory-monitor program repeats the same :gen_server.start_monitor
call with two directories. It checks the monitor reference, rejects
duplicate registration, queries and stops the live server, and then runs
ignored and rejected starts before consuming the original DOWN message.
An immediate mailbox check catches any extra monitor notifications.
The program matched pinned Erlang through Elixir with one, two and four
workers. Lookup returned nil after each set of failed starts.

### Different address forms at one call site

A registration parameter retains the protocol of each alternative while
widening its key. The compiler evaluates inputs once in their original
order and selects the address layout before resolving any directory.
The mixed-address program previously failed to compile a startup wrapper.
It now checks duplicate registration, lookup, calls, stops and cleanup.
The mixed-protocol program passes Erlang registrations through one
:gen_server.start call and checks actual ownership under the same key for
local, global and two via choices. Key evaluation is visible in the output.
Both programs matched pinned Elixir with one, two and four workers.

The mixed-directory program chooses either a local name or a via tuple
without starting a server. The lookup helper must link the directory
callbacks on its own. Its reachability check labels only the provider
as a receiver, even when the key and the callback pattern have the same
spelling. The actor result matched pinned Elixir on one, two and four
workers. The mixed-address, mixed-protocol and directory-monitor checks
cover receiver positions across both startup APIs.

### Addresses returned by helper functions

The returned-directory fixture previously compiled and then raised
FunctionClauseError in GenServer.whereis. A helper can return a via
tuple to both a lookup and an ordinary data consumer. Record which
parameters supply the result directory and follow those parameters
only at the calls that feed the lookup. The compiler can then preserve
the directory when specializing those functions. This test exercises
a fixed tuple, two functions that forward the directory and key, and
one that returns the whole address unchanged. Of eleven value aliases
only three serve as receivers. The actor matched pinned Elixir on one,
two and four workers.

The recursive-directory program alternates between two helpers with
opposite argument order. The initial source report identified both
directory inputs correctly, but the generated actor still failed on
lookup. The estimate for a recursive return had erased the provider
when joined with the base clause. Seed the estimate from the same
receiver facts as the specialized call and use the clause bindings
when estimating a clause result. The printed tuple stays ordinary data.
Lookup now matches pinned Elixir with one, two and four workers.

In indirect-directory the lookup passes its own address through a helper
before calling GenServer.whereis/1. A single traversal of forwarding
edges missed all three directory roles and the actor raised a function
clause error. Whenever return analysis discovers a parameter consumed
as an address, follow its callers and activate any pending helper
results passed at that position. Only the three directory arguments
are receivers. The printed address and all four keys remain data.
One, two and four workers match the pinned reference.

A helper can return the directory itself. The provider-helper fixture
tests both a function returning a module alias and an identity function
called on the same alias in two contexts. The source report marks the
function's literal return and the identity argument used in lookup.
The printed address, keys and pattern remain ordinary data. A receiver
specialized for a particular call retains its known atom when used as
the result of the helper. Previously that call produced an unrestricted
atom and the compiler could not resolve whereis_name/1. The resulting
actor matches pinned Elixir with one, two and four workers.

The provider-choice comparison calls one helper with a final if and
another with a case. Both worked at runtime but none of the four
returned aliases had receiver roles. Collect aliases only from branch
results, then match each expanded atom against the source names at those
sites. The pattern and both input labels remain data. The provider and
key each print once, in that order, for each inline lookup. The actor
matches the pinned reference with one, two and four workers.

The bound-provider fixture covers three more paths. A local binding
returns an unless result, a returned address embeds an if and a cond
compares an input label before selecting a provider. Six source aliases
are directory results. Neither key, the comparison operand nor the
caller's labels receive that role. The six lookups match pinned Elixir
on one, two and four workers.

### Recursive GenServer state

A server may save a deferred caller together with its entire previous
state. Growing a new tuple type on every analysis pass exhausted the
refinement limit. Once a tuple field carries the previous union or its
widened callback parameter, give that initializer a distinct recursive
type. Update its body only between passes. An unrelated union with
different atom facts can have the same Rust storage. The unit tests
distinguish those facts and verify that two different initializers
cannot change each other's state.

The deferred-stack comparison sends three asynchronous requests, releases
one, polls the oldest pending caller and releases the other two. The
observed replies are 30, 20 and 10, with a timeout on the poll. The
value-stack program pushes forty values by cast and checks every pop,
the final empty reply and the empty state through :sys.get_state/1.
Both previously stopped with EXN-TYPE-UNRESOLVED. Both now match the
separate pinned reference with one, two and four workers. The compiler
still uses the same sixteen-pass limit.

A direct field check missed a state inside a pair nested in a tuple or
list. Search the reachable layouts with cycle detection. The
container-stacks program starts both servers together and interleaves
forty pushes of positive and negative values. It checks each pop from
each server and reads back both empty states. The independent actor
matches the pinned reference on one, two and four workers.

Map fields can also contain the previous state. A literal map stores
all its values in a single union. An integer beside a recursive state
caused the compiler to add another map alternative on every pass.
Check the individual fields for the recurrence and give the combined
value union its own name. Recompute that union only between passes.
A unit test checks that the original union stays unchanged.

The map-stack actor pushes forty entries, uses :sys.replace_state/2
to push another entry above them and checks all forty-one pops. The
state query and the extra pop both return :empty. This program, the
two independent container stacks and the deferred caller stack matched
the pinned reference on one, two and four workers.

### Choosing a server callback

A start can select a callback from a finite set of module atoms. Bind
the operands once before dispatch. In the registered Erlang form the
address runs before the callback. Both APIs evaluate the callback
before the initial argument. Each branch then follows the ordinary
startup path for its selected module.

The selected-callback comparison covers a helper return, an inline
conditional and an assignment. All six branch results are receiver
sites. The three uses of those same module names as initial data
remain ordinary atoms. The output, including the evaluation order,
matched pinned Elixir and Erlang with one, two and four workers.

A Mix project can use Application.fetch_env! to select the callback.
The configured-server test reads the same atom from two different
settings. Only the handler path gains the receiver role. The state
read through :sys.get_state returns the label unchanged. Removing the
handler module reports EXN-CONFIG-MODULE for the exact handler path.
A separate pinned Mix build produced the same output as the independent
actor executable on one, two and four workers.

The callback-order test records each operand evaluation. Both Elixir
starts print the module and initial argument, followed by the name
and timeout in the order given. The named Erlang start prints the name
first. Each of the six starts checks the registered pid and the selected
state before stopping. All three worker counts matched pinned Elixir
and Erlang.

### Forwarding a selected callback

A call through two helpers previously lost the callback's possible
values at the first parameter. Keep the exact atom set in the instance
key for a computed module parameter. Other values still widen. Literal
module parameters already have a separate key.

Preserving those sets made all six starts succeed, but the alias report
still missed all six branch results. Follow the callback argument back
through the parameters of source functions. Activate the argument's
origins when the parameter is used as a module. The forwarded-callback
test checks the two branches of a helper, a conditional in an argument
and a saved result. None of the three labels gain a receiver role. The
six state queries matched the reference on one, two and four workers.

In the mixed source comparison otp_counter.select/2 chooses its own
module or the Elixir module AlternateCounter with an Erlang case. A
private Erlang function receives the module and starts the server.
Both start with 7. The Erlang callback retains 7 and the Elixir callback
doubles it. Reading the first server from Elixir and the second from
Erlang returned {7, 14} on one, two and four workers. The full Erlang
source comparison passed with the pinned oracle built separately.
The test requires both init/1 functions and the forwarding call to
appear in the independent compiler's reachability report.

### Selecting a supervisor

A callback chosen by a helper can select either ChoiceTree or
:ChoiceTree. They have different initializers. Both run in the new
supervisor with its local name already visible. The Elixir name option
runs last. The Erlang address runs first, even when a helper constructs
the entire tuple. A marker with the same spelling is ordinary data.

Erlang registers the atom nil in {:local, nil}. Elixir treats name: nil
as an unnamed start. Handle that distinction when emitting the call.
The supervisor-forward comparison checks registration, duplicate name
ownership and cleanup after stopping, then checks the unnamed Elixir
form. Both comparisons matched the pinned reference on one, two and
four workers.

### Child IDs in returned specifications

Two children with the same argument types can share a startup
function and differ in ID. Read each ID from its returned map inside
the supervisor. Check duplicates before starting children. Retain that
ID in the restart factory so a startup error names the actual child.

The supervisor-multiple and supervisor-rollback comparisons each
select between two supervisor modules. The first uses different
startup arities. The second uses the same arity and argument types
for both children. The second refusal names :refusing instead of
:right. Both results matched pinned Elixir with one, two and four
workers.

### Returned startup functions

Two child specifications can have identical argument types and call
different functions. The compiler records each module and function
together before the specifications reach the same list. A restart
reuses the selected pair and arguments. The extra facts affect
analysis only. Widening an argument or encountering an unknown target
discards the evidence required for exhaustive dispatch.

A list of one PID has the same storage as a list of two PIDs. Retain
the arity when joining child specifications. At startup the length
of the returned argument list selects a group of possible targets.
The module and function then select one member of that group. An
open list of unknown length does not establish any exact arities.

The supervisor-restarts comparison uses Worker.first/1, Other.second/1
and Worker.first/2. Worker.second/1 and Other.first/1 both exist and
would raise. The reachability check excludes them and distinguishes
a tuple printed as data. Stopping the first child triggers one_for_all.
All three children restart in order with new process IDs. The reference
and actor executable matched with one, two and four workers.

### Linking to a dead process

The dead-link actor waits for the matching monitor notification before
calling Process.link/1 twice. This establishes that the target has exited
without depending on scheduler timing. Previously the actor terminated
before either handler could inspect the failure. The rescue now binds
an ErlangError whose original value is :noproc and whose reason is nil.
The catch sees the atom :noproc directly. Both lines, including the
exception message, matched pinned Elixir with one, two and four workers.

With this example the alias comparison resolved all 20,558 references
in 1,009 test files with no assumptions about use. It confirmed 18,579
calls and structs and 1,673 module definitions.

### Recursive state in ETS and map keys

The type checker previously rejected every recursive server state as a
map key or ETS value. The term encoder already emits a function for
each storage layout. Its recursive calls descend through smaller values.
The checker now follows each recursive server layout once per encoding
check. It still checks later fields for unsupported values, including
a foreign handle after a recursive field. Mailbox projections, portable
hashes and inspection sorting keep their previous restrictions.

The stored-stack actor pushes forty entries and saves a copy of the
state in ETS. After popping all entries, the current state misses the
map lookup. The restored copy still matches the original key.

Deleting an ETS table takes the same access rights as writing it.
Remove its identity, name and owner association under the scheduler
lock, then release its contents after unlocking. A runtime test deletes
a public table, reuses the name under another owner and verifies that
the first owner's exit leaves the new table alone.

Both programs matched the pinned reference with one, two and four
workers, including repeated deletion, denied access and name reuse.
Across 1,013 test files the parser resolved all 20,600 traced references
with no assumptions about use. The comparison confirmed 18,614 calls
and structs and 1,678 module definitions.

### Rebuilding recursive states from their initial values

Before a recursive state has a name, successive passes see a one-entry
stack, a two-entry stack and so on. Keeping these temporary types after
naming the recursive state lets a pop feed the old layouts back into the
next pass. Start the named type with the states returned by init, then
analyze the callbacks again. When an atom is both the initial state and
a map value, the map's value type can have just one alternative during
that pass. Its storage must still follow later changes to the state.

The generated state types for value-stack, deferred-stack and stored-stack
each have two alternatives, down from four. A unit test also checks that
the original layouts disappear and the next pass leaves the type stable.
The tagged-stack actor resets a stack to a marker with the same entry tag
and arity, then pushes integers above it. The atom-stack actor pops two
atoms from nested maps. These two programs and all five earlier stack
programs matched both output streams from pinned OTP with one, two and
four workers.

### Returning a directory or callback through with

A successful with returns its last expression. On failure the selected
else clause supplies the result. Follow those expressions for receiver
roles in both source and expanded syntax. An alias in an effect, a
pattern, a via key or the server's startup argument can have the same
atom value as the selected module without being a receiver.

The with-directory comparison selects both a provider and a whole
address. The with-callback comparison starts a GenServer with a helper
that returns a different callback on each path. The independent harness
checks every value alias in source order and compares both output
streams on one, two and four workers.

A variable bound by a with generator receives the right side. For a
tuple or list pattern, follow the corresponding field of a literal
container of the same shape. Each field keeps its own source position.
This also applies to ordinary destructuring assignments. Comprehensions
use the same arrow syntax but bind elements of a collection.

The directory-fields comparison checks six receivers among fourteen
value aliases, including a directory selected from a pair of identical
atoms, a nested address and a saved provider. Ten directory and callback
programs matched both output streams with one, two and four workers.

For a literal map with atom keys, match the fields by key even when the
pattern gives them in a different order. A map containing an unknown
key does not establish a source field by this rule. The callback-fields
comparison uses a nested list, an ignored field and an argument whose
atom equals the callback. Only the selected provider and the fallback
carry receiver roles. The two starts returned the expected states on
one, two and four workers.

### Changing the state of a suspended GenServer

The local actor target supports :sys.change_code/4 and /5. In the
pinned OTP source, sys.do_cmd/6 accepts the command while suspended.
A running server replies with an unknown_system_msg error containing
the original command. The server callback is the running module's
code_change/3, even when the request names a different module.

Only {:ok, new_state} replaces the state. A thrown value follows the
same rule. An exit or exception becomes a failed reply and the server
keeps its state. A rejected {:error, reason} therefore comes back as
{:error, {:error, reason}}. A suspended server stays suspended after
the request. Its pending casts keep their mailbox order.

Six comparisons cover both arities, both startup APIs, a change from
an atom to a tuple, a queued cast, the default callback installed by
use GenServer and the undef frames of a bare module. The error cases
check the first source frame on a raise, a malformed return, a throw,
an exit and the original arguments in the caller's noproc exit. All
nineteen system request programs matched both streams from pinned OTP
with one, two and four workers. This invokes the callback compiled
into the executable. Loading new code at runtime remains outside the
native implementation.

Four further comparisons exercise message delivery during a code
change. A suspended server addressed by a global name sees the state
produced by the preceding cast. The callback returns that state as a
malformed result with both integer and atom arguments. Both the state
query and a subsequent call after resume confirm that the server kept
its state. A request to an absent name preserves the four arguments in
the caller's exit.

One callback waits for a release message that the caller sends only
after timing out. Its update commits, and a subsequent state query
leaves the caller's mailbox empty. In the timer case a cast waits until
the caller queues a suspend request, then arms a zero timeout. A code
change during suspension updates the state. On resume the timeout
handler sees the updated value. All four programs matched pinned OTP
on one, two and four workers.

### Server protocol coverage on December 18, 2026

Prioritize GenServer and its Erlang protocol. Rust supports both languages.
See docs/plan_context/otp-behaviours.md for verified behavior. Forwarded
startup preserves local, global and via registration. Forwarded via clients
retain the original address in failures. Inline and forwarded lookups
dispatch over finite directory choices. Both startup APIs evaluate the
address in source order and release the selected name. Directory receiver
roles follow conditional bindings and helpers returning a provider through
if, unless, case, cond and with. Callback selection and via addresses follow
both success and failure branches of with. Monitored startup through a
runtime directory preserves pending DOWN messages and cleans up failed
registrations. Startup and client wrappers accept mixed local, global and via
addresses. The source role follows if and case branches constructing whole
addresses. Returned and forwarded addresses preserve call-site receiver roles
through identity helpers. Recursive return analysis retains specialized
receiver identities across reordered parameters. On a standalone node abcast
delivers each occurrence of the local node and ignores missing names and
peers. Local multi_call supports repeated nodes, one deadline and ordered
reply and failure lists. Tuples, lists and maps can carry the entire previous
state, including deferred callers. Relative timers account for elapsed ticks
at the VM time limit. GenServer and :gen_server starts can select a callback
from a finite set of modules through helper calls and configuration. Both
Elixir option orders and the named Erlang form preserve operand effects.
Named starts check the directory in the caller, register in the child and
release failed initializations before returning. Missing call and cast
handlers use the current process identity. Unexpected messages produce
structured error reports. Calls and monitors preserve callback exceptions and
bad matches, including the first stack frame and the actual arguments on a
function clause failure. Callbacks can return via throw, including during
initialization. Both APIs handle startup timeouts and release the name before
returning. Erlang start_monitor installs the monitor before initialization
and removes its DOWN on a failed start. Supervisor calls child_spec/1 for
modules and pairs with a literal startup argument list. Permanent restarts
reuse computed values. Local :sys.get_state queries observe casts in order
and discard late replies. Suspended local GenServers defer ordinary messages
until resume and still process state queries and stops. System requests
distinguish invalid timeouts from an oversized receive after dispatch. Local
state replacement runs the function in the server and preserves the old state
on error, exit and throw. A caller whose request times out drops the late
reply while the update still commits. Local sys.change_code dispatches only
during suspension and preserves the old state on a failed callback. When the
caller times out, it discards the late reply while the server commits the
change. Local sys termination acknowledges before the callback finishes.
Compare full error frames and text crash reports against pinned OTP.
Supervisors now accept finite waits above 4294967295 ms at startup. Shutdown,
failed startup rollback and one_for_all recovery report timeout_value at the
receive after signaling the child. The comparison checks the first OTP frame.
Module child specifications and explicit startup tuples distinguish raw and
Elixir callbacks with the same short name. Registration now precedes the
runtime initialization hook. Module-based Supervisor.start_link and
:supervisor.start_link select among finite callbacks, preserve computed local
registration and run init in the supervisor process after any local
registration. Startup preserves invalid flag values, duplicate IDs, callback
exceptions and child refusal reasons. Duplicate name acquisition skips init.
One callback can either ignore startup or return a supervisor plan. The
compiler preserves each returned module, function and arity through startup
and restart, even for different lengths of the same homogeneous argument
list. Supervisor.stop waits for child shutdown and name release. The system
termination reply precedes child cleanup. Module child specifications can
choose restart and shutdown policies at runtime. Callback clauses may select
different startup modules, functions, arguments and policies for the same
child ID and arity.

### GenServer callback callers

The independent actor comparison checks the three OTP callers after
a failing callback against OTP 28.5.0.8. It checks function names,
arities, filenames and line numbers in order. An ordinary call and
an asynchronous request enter the same call handler. A cast, a
message, a receive timeout and a continuation follow the paths
observed for each callback. Initialization and termination use their
own frames.

The function that starts a server runs in the parent process. Its
call site does not appear in the child stack. A rescue in the callback
can read the active callers before the server exits. The Rust emitter
scopes them to the running callback when the program reads a caught
stack. An escaping exception retains its callers after that scope
ends. An explicit exit still carries the supplied reason alone.

The exception raised by `terminate/2` reaches the caller of
`GenServer.stop/1` and a separate monitor. The stop caller used to
receive the atom `:error` even though the monitor received the
exception. The test compares both with OTP at one, two and four
workers. Matching the top source locations and the complete text
reports remains open.

With seven user frames, only the first OTP caller fits the
eight-frame default. The comparison checks their exact order and
rejects a ninth frame. An exception computing the argument to
`GenServer.start/2` retains the parent caller. The Erlang
`:gen_server.stop/1` test requires the unwrapped exception and stack.
The Elixir stop test checks its separate context tuple.

### Source locations in user callbacks

The Rust project loader passes each application's relative source
path to ordinary Elixir definitions. Diagnostics keep the original
file path. Explicit locations provided by a macro remain separate.
A failed assignment uses the location of the match, even when the
following expression would have returned the block's value.

The pinned Mix comparison checks the filename, line and remaining
location entries from a failed match in `handle_call/3`, a raising
helper and a failing cast. Both the caller and monitor attribute
the bad match to line 34 of `lib/server_crashes.ex`. The original
actor stack named the sandbox directory and line 35 instead.

### Erlang callback errors in a Mix application

An Erlang callback raising `erlang:error(failed)` used to produce
`:error` without a stack in a synchronous exit and a separate monitor.
Retaining atoms alone still lost `{:failed, 42}`. Reachable raises now
contribute their sendable payloads to the actor failure layouts. Both
paths use the same runtime representation to find the retained term.
The ordinary error path preserves its source stack. Arithmetic and
bad argument errors keep their specialized handling.

The pinned comparison checks two atoms, a tuple and an arithmetic
error from four clauses of the same Erlang callback. Each location in
`extra/failed_server.erl` occurs twice with the expected OTP callers.
It also checks the request in the call exit and exact metadata on both
the Erlang and Elixir frames at one, two and four workers. Text crash
reports still differ, including the last message and missing reports
for invalid callback returns and failures during termination.

### Messages and state in crash reports

The original independent program printed 16 reports where OTP printed
19. The missing reports covered an invalid callback return and two
failures during shutdown. A stop now carries the last message to the
termination callback. A failed termination can change the exit reason.
The report uses that final reason and the state passed to termination.

The reference redirects the pinned Logger handler to standard error
and flushes it. The comparison still checks the program's entire
standard output. It also compares the ordered message and state lines
on one, two and four workers. Call requests identify a local caller,
including alias requests. Casts retain the cast tag. A continuation
carries its action, an info callback its input and a timeout its atom.
The comparison replaces each reference caller PID with the existing
local PID display. Full reason formatting and client stacks remain open.

One more pair of stops checks silence as well as output. A cast
returning a normal stop leaves no report if termination succeeds.
If termination raises, the twentieth report names the original cast
and carries the final state. Servers without a termination callback
skip formatting the request on normal and shutdown atom exits.

### Shutdown tuple arity

Crash reporting now uses the same structural shutdown test as the
supervisor. The actor exits with its original reason in all three
cases. Both `:shutdown` and `{:shutdown, :planned}` are quiet.
`{:shutdown, :unexpected, 3}` produces a single report with the
original cast and closing state. A prefix test on the displayed
reason previously hid the third case. The pinned comparison checks
all 21 last messages and states with one, two and four workers.
The full text of exception reports remains open.

### Failure headings

The native report uses the callback exception or stop reason. It leaves
the actual reason and stack intact for callers and monitors. A failure
in terminate/2 replaces the previous heading as well as its reason.
The independent comparison checks 21 headings in report order,
including the values in the two multiline match failures, the invalid
callback return and the unnormalized Erlang errors. The missing handler
test extracts the RuntimeError message from both the failed call and
the monitor and requires both messages in program output.

### Server frames and macro locations

The comparison preserves every line from the heading through the state.
All 149 lines across 21 reports match with one, two and four workers.
These include 80 server frames with source files and lines, arguments
on the failing clause, and the eight-frame limit on a deep call.
An explicit exit includes callback frames. A returned stop does not.

The compiler keeps the provider filename on a macro-generated definition.
A separate user macro test checks that the next local definition still
names its own file. The default GenServer callbacks use the pinned Elixir
1.20.5 provider path and line metadata. Recheck the definition and raise
sites when updating Elixir. The OTP dispatch locations track OTP 28.5.0.8.

The comparison normalizes local process identifiers and strips the two
known application version labels. Native application labels, client
stacks and the full set of builtin frames remain open.

### Stop descriptions

The crash fixture compares 25 reports including 84 server frames.
The four additional checks cover a returned timeout, an explicit
noproc exit, an invalid-return tuple supplied as a stop reason and
a timeout paired with a GenServer call. The latter includes a second
line showing the underlying exit. All four retain their original
monitor values. The comparison checks 166 lines for each worker count.

The formatter selects atom and pair cases from the value layout.
For the nested call it recognizes an atom reason, atom module, atom
function and proper argument list. Other layouts still use ordinary
term inspection. This does not establish general Exception.format_exit
parity for recursive reasons or failures nested inside exceptions.

### Application labels

The native compiler uses the module list and vsn metadata from each
application resource. It emits labels only for reachable modules.
The OTP dispatch frames use the stdlib version paired with the
pinned callback positions. The crash comparison now retains every
application label. It checks 26 project frames and 58 stdlib frames
in the 25 reports. Changing just the project name and version in a
separate build changed all 26 project labels and left the 58 stdlib
labels alone. The only normalization within those 166 lines is the
local PID in a last-message line. Timestamps, process names in the
opening line and client stacks are outside the comparison.

### Synchronous clients and server headings

The crash comparison now checks registered and anonymous headings,
client liveness and the synchronous client frames through the user's
entry point. A tail call drops the forwarding function. The two OTP
frames leave space for six application frames at depth eight. A call
with infinite timeout waits at a different location in gen.erl. The
test checks both GenServer.call/3 and the two Erlang arities. Across
26 reports the comparison checks 277 lines with one, two and four
workers. It replaces local PID numbers, removes the Logger timestamp
and stops before the external evaluator frames.

An actor publishes its wait while the call is live and clears it on
return or cancellation. A late failure describes what the client is
doing when the server reports. A two-server probe confirmed that the
first request can time out and the second server's call will appear.

Only functions leading to a synchronous call need live caller paths.
Keep a bounded set of references in the task scope. Wrapping each
nested future in another async function caused a worker stack overflow
in the depth test. Returning the scoped future directly reduced the
outer call future from 55,648 to 1,528 bytes on Linux AMD64. Recursive
calls already use a boxed future. Scoping it directly avoids a circular
Send obligation in the telemetry handler.

A client using send_request can move on before the crash. This test
checks its liveness and leaves its asynchronous stack open.

### Builtin failures during calls

The pinned comparison now covers division by zero and invalid arguments
to element, length and map_size. Each builtin frame carries the original
arguments. The reason appears in both the monitor and the caller output.
The 30 crash reports compare 346 normalized lines for each of one, two
and four workers. The asynchronous client stack remains open.

The map_size case previously stopped in analysis when every possible
argument was a non-map. Emit the existing runtime failure for that case
as well. A separate source comparison observes evaluation of the argument
once, the offending term in BadMapError and a successful map size in
both native and actor builds.

### Asynchronous waits and size errors

The crash fixture checks 447 lines in 36 reports at one, two and four
workers. It covers wait_response and receive_response for an individual
request and a collection. The server yields until the requesting
process is in the expected OTP wait. The client exposes the wait
after evaluating the arguments and restores its previous frame on
return or cancellation. Only the native gen_server helpers supply
those wait frames.

A failing tuple_size, byte_size or bit_size operation reports the
original argument in both the caller and monitor stacks. The native
and actor comparisons also check a raw badarg catch, the translated
exception and the order of effects for statically incompatible inputs.

### Binary slice failures

Both forms of binary_part preserve a nonbinary subject and the original
position and length arguments. The expanded comparison checks 484 lines
in 38 reports on one, two and four workers. Each bad call must produce
the same argument list in the caller and in the monitor. Independent
native and actor programs also check range errors and side effects.
The separate expander comparison matched all 996 modules.

### Failed initialization and termination

The pinned comparison checks 524 lines across 43 reports for each of
one, two and four workers. Failed initialization returns the startup
reason. A throw in terminate/2 is an ordinary callback return. An exit
in terminate/2 replaces the original reason and reports the callback
stack, even for normal, shutdown and a two-element shutdown tuple.
Returning those reasons normally remains quiet.

The original implementation incorrectly delivered nocatch for a throw.
It also returned error to a caller while the monitor received the actual
shutdown tuple. Both observers now receive the same replacement reason,
including an exit in a private helper. The test also checks a caught
exit and a separate monitored process outside the server.

The integrated program requests stacktraces in other functions. Building
the termination entry separately exposed missing source locations in a
program without those requests. Both builds must produce the same five
termination reports and 15 observations. The comparison retains the
callback location, OTP frames, message and state. It covers these local
GenServer scenarios, leaving general Logger startup to its own check.
