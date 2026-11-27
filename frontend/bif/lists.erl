%% Erlang definitions of lists built-in functions that the native compiler
%% has no adapter for. Library loading substitutes them for the NIF stubs
%% of the real module. Each must agree with the BIF for every input,
%% including the argument errors it reports; tests/erlang/shims.exs checks
%% them against the BIFs. exnative_bif:argument_error/1 raises badarg and
%% reports the given argument lines as Elixir does, or a plain "argument
%% error" for an empty binary.
-module(lists).
-export([keymember/3, keyfind/3, keysearch/3, member/2, reverse/2]).

%% Positions beyond the largest small integer are rejected; Elixir then
%% reports only the shape of an improper or non-list third argument.
-define(MAX_SMALL, 16#7FFFFFFFFFFFFFF).

keymember(Key, N, List) ->
    exnative_key_arguments(N, List),
    exnative_keymember(Key, N, List).

exnative_keymember(Key, N, [Element | Rest]) ->
    case exnative_key_match(Key, N, Element) of
        true -> true;
        false -> exnative_keymember(Key, N, Rest)
    end;
exnative_keymember(_Key, _N, []) ->
    false;
exnative_keymember(_Key, _N, _Tail) ->
    exnative_bif:argument_error(<<"  * 3rd argument: not a proper list\n">>).

keyfind(Key, N, List) ->
    exnative_key_arguments(N, List),
    exnative_keyfind(Key, N, List).

exnative_keyfind(Key, N, [Element | Rest]) ->
    case exnative_key_match(Key, N, Element) of
        true -> Element;
        false -> exnative_keyfind(Key, N, Rest)
    end;
exnative_keyfind(_Key, _N, []) ->
    false;
exnative_keyfind(_Key, _N, _Tail) ->
    exnative_bif:argument_error(<<"  * 3rd argument: not a proper list\n">>).

keysearch(Key, N, List) ->
    exnative_key_arguments(N, List),
    exnative_keysearch(Key, N, List).

exnative_keysearch(Key, N, [Element | Rest]) ->
    case exnative_key_match(Key, N, Element) of
        true -> {value, Element};
        false -> exnative_keysearch(Key, N, Rest)
    end;
exnative_keysearch(_Key, _N, []) ->
    false;
exnative_keysearch(_Key, _N, _Tail) ->
    exnative_bif:argument_error(<<"  * 3rd argument: not a proper list\n">>).

%% Key functions compare with ==, so 1 matches 1.0.
exnative_key_match(Key, N, Element) when is_tuple(Element), tuple_size(Element) >= N ->
    element(N, Element) == Key;
exnative_key_match(_Key, _N, _Element) ->
    false.

%% A valid position searches lazily, so an improper tail fails only if the
%% search reaches it. An invalid position also reports the list's shape.
exnative_key_arguments(N, List) when is_integer(N), N > ?MAX_SMALL ->
    case exnative_list_shape(List) of
        proper -> exnative_bif:argument_error(<<>>);
        improper -> exnative_bif:argument_error(<<"  * 3rd argument: not a proper list\n">>);
        other -> exnative_bif:argument_error(<<"  * 3rd argument: not a list\n">>)
    end;
exnative_key_arguments(N, List) when is_integer(N), N > 0, is_list(List) ->
    ok;
exnative_key_arguments(N, _List) when is_integer(N), N > 0 ->
    exnative_bif:argument_error(<<"  * 3rd argument: not a list\n">>);
exnative_key_arguments(N, List) when is_integer(N) ->
    case exnative_list_shape(List) of
        proper -> exnative_bif:argument_error(<<"  * 2nd argument: out of range\n">>);
        improper -> exnative_bif:argument_error(<<"  * 2nd argument: out of range\n  * 3rd argument: not a proper list\n">>);
        other -> exnative_bif:argument_error(<<"  * 2nd argument: out of range\n  * 3rd argument: not a list\n">>)
    end;
exnative_key_arguments(_N, List) ->
    case exnative_list_shape(List) of
        proper -> exnative_bif:argument_error(<<"  * 2nd argument: not an integer\n">>);
        improper -> exnative_bif:argument_error(<<"  * 2nd argument: not an integer\n  * 3rd argument: not a proper list\n">>);
        other -> exnative_bif:argument_error(<<"  * 2nd argument: not an integer\n  * 3rd argument: not a list\n">>)
    end.

exnative_list_shape([]) -> proper;
exnative_list_shape([_ | Rest]) ->
    case exnative_list_shape(Rest) of
        other -> improper;
        Shape -> Shape
    end;
exnative_list_shape(_) -> other.

%% member/2 compares exactly, so 1 does not match 1.0.
member(Element, List) when is_list(List) ->
    exnative_member(Element, List);
member(_Element, _List) ->
    exnative_bif:argument_error(<<"  * 2nd argument: not a list\n">>).

exnative_member(Element, [Head | Rest]) ->
    case Head =:= Element of
        true -> true;
        false -> exnative_member(Element, Rest)
    end;
exnative_member(_Element, []) ->
    false;
exnative_member(_Element, _Tail) ->
    exnative_bif:argument_error(<<"  * 2nd argument: not a proper list\n">>).

%% The first list must be proper; the tail may be any term.
reverse(List, Tail) when is_list(List) ->
    exnative_reverse(List, Tail);
reverse(_List, _Tail) ->
    exnative_bif:argument_error(<<"  * 1st argument: not a list\n">>).

exnative_reverse([Head | Rest], Tail) ->
    exnative_reverse(Rest, [Head | Tail]);
exnative_reverse([], Tail) ->
    Tail;
exnative_reverse(_Improper, _Tail) ->
    exnative_bif:argument_error(<<"  * 1st argument: not a proper list\n">>).
