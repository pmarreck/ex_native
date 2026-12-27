defmodule RaisingParts do
  defmodule Other do
    def fail(text), do: raise(ArgumentError, text)

    def checked({:error, text}), do: raise(ArgumentError, text)
    def checked(value), do: value
  end

  # A part of a tuple or list always raises. The parts before it run once and
  # in order, those after it never. The stack names the same callers.
  def main do
    caught(fn -> tuple() end)
    caught(fn -> first() end)
    caught(fn -> list() end)
    caught(fn -> tail() end)
    caught(fn -> improper() end)
    caught(fn -> other_tuple() end)
    caught(fn -> other_list() end)
    caught(fn -> other_tail() end)
    caught(fn -> other_improper() end)
    caught(fn -> nested() end)
    # These always raise too, but only for the values that they get here, so
    # Erlang's compiler keeps the frame of their caller.
    caught(fn -> clause_tuple() end)
    caught(fn -> clause_list() end)
    caught(fn -> clause_tail() end)
    caught(fn -> clause_argument() end)
    caught(fn -> clause_statement() end)
    caught(fn -> branch_tuple() end)
    caught(fn -> through_tuple() end)
    caught(fn -> library_tuple() end)
    # Erlang's compiler knows what the arguments have to be for a return.
    caught(fn -> {:result, number("text")} end)
    caught(fn -> {:result, number_last("text")} end)
    caught(fn -> {:result, pair({1, 2, 3})} end)
    caught(fn -> {:result, pair_last({1, 2, 3})} end)
    caught(fn -> {:result, on_case("text")} end)
    caught(fn -> {:result, matched("text")} end)
    caught(fn -> wrapped(number("argument")) end)
    # But not if the function passes them on.
    caught(fn -> {:result, passed("text")} end)
    # The caller does not know which clause it gets.
    caught(fn -> unknown_tuple(pick()) end)
    caught(fn -> unknown_list(pick()) end)
    caught(fn -> unknown_last(pick()) end)
    caught(fn -> other_clause_tuple(pick()) end)
    caught(fn -> other_clause_last(pick()) end)
    # The anonymous function is the caller.
    caught(fn -> {:result, checked({:error, "anonymous"})} end)
    caught(fn -> {:result, Other.checked({:error, "anonymous other"})} end)
    caught(fn -> checked({:error, "anonymous last"}) end)
    # Elixir calls erlang:error/3 for these. Erlang's compiler does not know
    # that this one never returns.
    caught(fn -> {:result, text("literal")} end)
    caught(fn -> {:result, plain()} end)
    caught(fn -> {:result, struct_only()} end)
    caught(fn -> wrapped(text("argument")) end)
    # It knows these.
    caught(fn -> {:result, listed("listed")} end)
    caught(fn -> {:result, direct("direct")} end)
    # Every clause and branch of these raises.
    caught(fn -> all_tuple() end)
    caught(fn -> all_argument() end)
    IO.puts("done")
  end

  def tuple, do: {shown(1), fail("tuple"), shown(2)}
  def first, do: {fail("first"), shown(1)}
  def list, do: [shown(1), fail("list"), shown(2)]
  def tail, do: [shown(1) | fail("tail")]
  def improper, do: [shown(1), fail("improper") | shown(2)]

  def other_tuple, do: {shown(1), Other.fail("tuple"), shown(2)}
  def other_list, do: [shown(1), Other.fail("list"), shown(2)]
  def other_tail, do: [shown(1) | Other.fail("tail")]
  def other_improper, do: [shown(1), Other.fail("improper") | shown(2)]

  # The value of the first part is in use after that.
  def nested do
    kept = shown(7)
    inner = {kept, [shown(8), {Other.fail("nested " <> Integer.to_string(kept)), shown(9)}]}
    {inner, shown(kept)}
  end

  def clause_tuple, do: {:result, checked({:error, "clause tuple"})}
  def clause_list, do: [shown(1), checked({:error, "clause list"})]
  def clause_tail, do: [shown(1) | checked({:error, "clause tail"})]
  def clause_argument, do: wrapped(checked({:error, "clause argument"}))

  def clause_statement do
    checked({:error, "clause statement"})
    shown(1)
  end

  def branch_tuple, do: {:result, branched({:error, "branch"})}
  def through_tuple, do: {:result, through({:error, "through"})}
  def library_tuple, do: {:result, digits("x")}
  def number(value) when is_integer(value), do: value
  def number(_), do: raise(ArgumentError, "number")
  def number_last(value) when is_binary(value), do: raise(ArgumentError, "number last")
  def number_last(value) when is_integer(value), do: value
  def pair({one, _}), do: one
  def pair(_), do: raise(ArgumentError, "pair")
  def pair_last({_, _, _}), do: raise(ArgumentError, "pair last")
  def pair_last({one, _}), do: one

  def on_case(value) do
    case value do
      {:ok, found} -> found
      _ -> raise ArgumentError, "case"
    end
  end

  def matched(value) do
    {:other, found} = value
    found
  end

  def passed(value), do: number(value)

  def text(text), do: raise(text)
  def plain, do: raise(ArgumentError)
  def struct_only, do: raise(%ArgumentError{message: "struct"})
  def listed(text), do: raise(ArgumentError, message: text)
  def direct(text), do: :erlang.error(ArgumentError.exception(text))

  def unknown_tuple(value), do: {:result, checked(value)}
  def unknown_list(value), do: [checked(value), shown(1)]
  def unknown_last(value), do: checked(value)
  def other_clause_tuple(value), do: {:result, Other.checked(value)}
  def other_clause_last(value), do: Other.checked(value)

  def pick, do: if(System.argv() == [], do: {:error, "unknown"}, else: 1)

  def all_tuple, do: {:result, always({:error, "all"})}
  def all_argument, do: wrapped(always(:other))

  def checked({:error, text}), do: raise(ArgumentError, text)
  def checked(value), do: value

  def branched(value) do
    case value do
      {:error, text} -> raise ArgumentError, text
      _ -> value
    end
  end

  def through(value), do: checked(value)
  def digits(text), do: String.to_existing_atom(text <> "_is_no_atom_here")

  def always({:error, text}), do: raise(ArgumentError, text)
  def always(:other), do: raise(ArgumentError, "other")

  def wrapped(value), do: {:wrapped, value}

  def fail(text), do: raise(ArgumentError, text)

  def shown(number) do
    IO.puts(number)
    number
  end

  def caught(fun) do
    fun.()
    IO.puts("no error")
  rescue
    error in [ArgumentError, MatchError, RuntimeError] ->
      IO.puts(Exception.message(error))
      IO.inspect(frames(__STACKTRACE__))
  end

  # Up to the function that calls these.
  defp frames([{RaisingParts, :caught, _, _} | _]), do: []

  defp frames([{_, name, _, location} | rest]),
    do: [{name, Keyword.get(location, :line)} | frames(rest)]

  defp frames([]), do: []
end
