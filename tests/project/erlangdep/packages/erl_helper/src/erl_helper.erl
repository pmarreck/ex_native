-module(erl_helper).
-export([classify/1, sum/1, tally/2, safe_div/2, squares/1, decode/1, guarded/1, strict/1, describe/1, sign/1, remember/1, call_double/2, checked_double/1, tagged/2, where/0]).
-record(acc, {count = 0, total = 0}).

classify(X) when is_integer(X), X > 0 -> positive;
classify(0) -> zero;
classify(X) when is_integer(X) -> negative.

sum(L) -> sum(L, 0).
sum([], A) -> A;
sum([H | T], A) -> sum(T, A + H).

tally(List, Limit) ->
    R = count(List, Limit, #acc{}),
    case R of
        #acc{count = 0} -> none;
        #acc{count = C, total = T} -> {C, T}
    end.

count([], _Limit, Acc) -> Acc;
count([X | Rest], Limit, #acc{count = C, total = T} = Acc) when X =< Limit ->
    count(Rest, Limit, Acc#acc{count = C + 1, total = T + X});
count([_ | Rest], Limit, Acc) -> count(Rest, Limit, Acc).

safe_div(A, B) ->
    try A div B of
        Q -> {ok, Q}
    catch
        error:badarith -> {error, divide_by_zero}
    end.

squares(L) -> [X * X || X <- L, X rem 2 =:= 0].

decode(<<Len:8, Body:Len/binary, Rest/binary>>) -> {Body, Rest};
decode(Other) -> {raw, Other}.

guarded(X) ->
    try risky(X) of
        Value -> {ok, Value}
    catch
        throw:Thrown -> {thrown, Thrown};
        error:{bad_input, Input} -> {bad_input, Input}
    end.

risky(throw) -> throw(thrown);
risky(N) when is_integer(N) -> N + 1;
risky(Other) -> error({bad_input, Other}).

sign(X) ->
    if
        X > 0 -> positive;
        X < 0 -> negative
    end.

strict(X) ->
    {ok, V} = X,
    V.

describe(#{name := Name} = Map) -> {Name, maps:size(Map)};
describe(_) -> unknown.

%% The process dictionary: put/2 returns the previous value, and erasing a
%% key nothing stored returns undefined.
remember(X) ->
    Previous = put(last_seen, X),
    {Previous, get(last_seen), erase(never_stored)}.

%% A call through a module variable, resolved for a literal module.
call_double(M, X) -> M:double(X).

%% erlang:error/2 with badarg, as OTP code reports a bad argument.
checked_double(X) when is_integer(X), X >= 0 -> 2 * X;
checked_double(X) -> erlang:error(badarg, [X]).

%% When the argument types prove the first clause's guards, the second
%% clause is unreachable, so its unsupported built-in call is never
%% compiled.
tagged(Name, Items) when is_atom(Name), is_list(Items) -> {Name, length(Items)};
tagged(Name, Items) -> erlang:process_info(self(), [Name | Items]).

%% Native programs run on one node that is not distributed.
where() -> node().
