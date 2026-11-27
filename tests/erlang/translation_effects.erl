-module(translation_effects).
-export([strict/1, sign/1, echo/1, pick/2, map_ops/2, key_lookup/2, decode/1, caught/1, mailbox/1, counter/1, dynamic/3, nested/1, bits/1, maybe_sum/2, nap/1, drain/1, flush_first/1, rethrow/1]).

map_ops(M, K) when is_map(M) ->
    M1 = M#{K => 1, extra => [K]},
    case M1 of
        #{count := C} -> M1#{count := C + 1};
        _ -> maps:put(seen, true, M1)
    end.

key_lookup(K, M) ->
    case M of
        #{K := V} -> {found, V};
        #{} -> missing
    end.

decode(<<Len:8, Body:Len/binary, Rest/binary>>) -> {Body, Rest};
decode(<<Tag:4, Value:12/little, _/bits>>) -> {short, Tag, Value};
decode(Other) -> {raw, Other}.

caught(X) ->
    case catch risky(X) of
        {'EXIT', {Reason, _Stack}} -> {error, Reason};
        {'EXIT', Reason} -> {exit, Reason};
        Value -> {ok, Value}
    end.

risky(throw) -> throw(thrown);
risky(exit) -> exit(gone);
risky(error) -> error(broken);
risky(N) when is_integer(N) -> N div (N - 1).

mailbox(N) ->
    Self = self(),
    [Self ! {item, I} || I <- lists:seq(1, N)],
    collect([]).

collect(Acc) ->
    receive
        {item, I} -> collect([I | Acc])
    after 0 -> lists:reverse(Acc)
    end.

counter(L) ->
    Add = fun Loop([], A) -> A; Loop([H | T], A) -> Loop(T, A + H) end,
    Scale = fun(X) -> X * length(L) end,
    lists:map(Scale, [Add(L, 0) | L]).

dynamic(M, F, A) ->
    try apply(M, F, A) of
        R -> {ok, R}
    catch
        Class:Reason -> {Class, Reason}
    end.

nested(L) ->
    [{X, Y} || X <- L, is_integer(X), Y <- lists:seq(1, X), (X + Y) rem 3 =:= 0].

bits(B) ->
    << <<(X bxor 16#55):8>> || <<X:8>> <= B >>.

maybe_sum(A, B) ->
    if
        is_integer(A), is_integer(B) -> A + B;
        is_number(A) orelse is_number(B) -> partial;
        true -> none
    end.

echo(X) ->
    P = spawn(fun() -> receive {From, M} -> From ! {self(), {echoed, M}} end end),
    P ! {self(), X},
    receive {P, R} -> R end.

pick(Limit, Wait) ->
    self() ! {n, 1}, self() ! {n, 50}, self() ! {n, 7},
    Got = receive {n, N} when N > Limit -> {first_above, N} after Wait * 2 -> nothing end,
    Rest = collect([]),
    {Got, Rest}.

strict(X) ->
    {ok, V} = X,
    V.

sign(X) ->
    if
        X > 0 -> positive;
        X < 0 -> negative
    end.

%% A receive without clauses only waits; an invalid timeout raises
%% timeout_value.
nap(T) ->
    receive
    after T -> {slept, T}
    end.

%% A receive whose only clause matches any message compiles to a loop with
%% no case over the message, as in gen_server's main loop.
drain(N) ->
    [self() ! {m, I} || I <- lists:seq(1, N)],
    take_all(N + 1).

take_all(0) -> [];
take_all(N) ->
    receive
        Msg -> [Msg | take_all(N - 1)]
    after 0 -> []
    end.

%% A clause whose value goes unused ends at the message removal, as in
%% gen:monitor_return/1.
flush_first(Tag) ->
    self() ! {other, 1},
    self() ! {Tag, 2},
    receive {Tag, _} -> ok end,
    receive Left -> {left, Left} after 0 -> empty end.

%% erlang:raise/3 with a caught stacktrace compiles to the raw_raise primop,
%% as in gen_statem.
rethrow(Kind) ->
    try
        try trigger(Kind)
        catch Class:Reason:Stack -> erlang:raise(Class, {wrapped, Reason}, Stack)
        end
    catch C:R -> {C, R}
    end.

trigger(throw) -> throw(t);
trigger(exit) -> exit(e);
trigger(error) -> error(r);
trigger(none) -> fine.
