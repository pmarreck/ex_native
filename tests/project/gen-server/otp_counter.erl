-module(otp_counter).
-behaviour(gen_server).
-define(API, [preprocessed/1]).
-export(?API).
-define(OWNER, ?MODULE).
-define(ADD(Amount), {add, Amount}).
-define(TWICE(X), 2 * X).
-define(OBSERVE, ?OWNER).
-define(OBSERVE(X), {X, ?LIMIT}).
-ifndef(COUNTER_LIMIT).
-define(LIMIT, 16#2A).
-else.
-define(LIMIT, ?COUNTER_LIMIT).
-endif.
-define(HERE, ?LINE).
-export([select/2, start/1, bump/2, read/1, pause/1, state/1, replace/2, resume/1, init/1, handle_call/3, handle_cast/2]).

start(N) -> gen_server:start(?OWNER, N, []).
bump(Pid, N) -> gen_server:cast(Pid, ?ADD(N)).
read(Pid) -> gen_server:call(Pid, read).
pause(Pid) -> sys:suspend(Pid).
state(Pid) -> sys:get_state(Pid, infinity).
replace(Pid, Delta) -> sys:replace_state(Pid, fun(State) -> State + Delta end, infinity).
resume(Pid) -> sys:resume(Pid, 5000).
init(N) -> {ok, N}.
handle_call(read, _From, State) -> {reply, State, State};
handle_call(thrown, _From, State) -> erlang:throw({reply, State + 1, State + 2});
handle_call(manual, From, State) ->
    ok = gen_server:reply(From, State),
    {noreply, State}.
handle_cast(?ADD(N), State) -> {noreply, State + N}.

select(Flag, N) ->
    Module = case Flag of
        true -> ?MODULE;
        _ -> 'Elixir.AlternateCounter'
    end,
    start_selected(Module, N).

start_selected(Module, N) -> gen_server:start(Module, N, []).

preprocessed(N) ->
    {?OBSERVE, ?OBSERVE(?TWICE(N + 3)), line_number(), label()}.

line_number() -> ?HERE.
-undef(OBSERVE).
-ifdef(OBSERVE).
label() -> stale.
-else.
-define(OBSERVE(), current).
label() -> ?OBSERVE().
-endif.
