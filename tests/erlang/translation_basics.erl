-module(translation_basics).
-export([classify/1, sum/1, tally/2, safe_div/2, squares/1]).
-record(acc, {count = 0, total = 0}).

classify(X) when is_integer(X), X > 0 -> positive;
classify(0) -> zero;
classify(X) when is_integer(X) -> negative.

sum(L) -> sum(L, 0).
sum([], A) -> A;
sum([H | T], A) -> sum(T, A + H).

tally(List, Limit) ->
    R = lists:foldl(fun(X, #acc{count = C, total = T} = Acc) when X =< Limit -> Acc#acc{count = C + 1, total = T + X};
                       (_, Acc) -> Acc end, #acc{}, List),
    case R of
        #acc{count = 0} -> Res = none;
        #acc{count = C, total = T} -> Res = {C, T}
    end,
    {result, Res}.

safe_div(A, B) ->
    try A div B of
        Q -> {ok, Q}
    catch
        error:badarith -> {error, divide_by_zero}
    end.

squares(L) -> [X * X || X <- L, X rem 2 =:= 0].
