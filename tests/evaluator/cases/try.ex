# try: what rescue binds for each error the evaluator raises, normalized
# to Elixir's exception with the fields Elixir fills from the stacktrace,
# what catch sees, else and its try_clause, after, and the order of the
# handlers.
defmodule EvalCase.RescueRaised do
  def run do
    [
      rescued(fn -> id(:a) + 1 end),
      rescued(fn -> {:ok, _} = id(:error) end),
      rescued(fn -> case id(3), do: (1 -> :one) end),
      rescued(fn -> cond do: (id(false) -> :never) end),
      rescued(fn -> id(%{a: 1}).b end),
      rescued(fn -> %{id(%{a: 1}) | z: 1} end),
      rescued(fn -> :erlang.map_get(:k, id(%{})) end),
      rescued(fn -> id(5).field end),
      rescued(fn -> id(3).(1) end),
      rescued(fn -> :erlang.error({:badbool, :and, id(1)}) end),
      rescued(fn -> :erlang.error(:custom) end),
      rescued(fn -> :erlang.error({:custom, id(1)}) end)
    ]
  end

  defp rescued(fun) do
    try do
      fun.()
    rescue
      exception -> exception
    end
  end

  defp id(x), do: x
end

defmodule EvalCase.RescueFunctions do
  def run do
    [
      rescued(fn -> only_one(id(2)) end),
      rescued(fn -> __MODULE__.only_one(1) end),
      rescued(fn -> EvalCase.RescueFunctions.missing(id(1)) end),
      rescued(fn -> public(id(2)) end)
    ]
  end

  def public(x) when is_atom(x), do: x

  defp only_one(1), do: :one

  defp rescued(fun) do
    try do
      fun.()
    rescue
      exception -> exception
    end
  end

  defp id(x), do: x
end

defmodule EvalCase.RescueArguments do
  def run do
    [
      rescued(fn -> elem(id({1}), 5) end),
      rescued(fn -> put_elem(id({1}), 5, :x) end),
      rescued(fn -> :erlang.element(id(:a), :x) end),
      rescued(fn -> hd(id([])) end),
      rescued(fn -> tl(id(:x)) end),
      rescued(fn -> length(id([1 | 2])) end),
      rescued(fn -> tuple_size(id(:x)) end),
      rescued(fn -> map_size(id(:x)) end),
      rescued(fn -> abs(id(:x)) end),
      rescued(fn -> :erlang.atom_to_binary(id(1)) end),
      rescued(fn -> is_function(id(:f), -1) end),
      rescued(fn -> id([1]) ++ id(:x) end),
      rescued(fn -> :erlang.error(:badarg) end),
      rescued(fn -> not id(3) end)
    ]
  end

  defp rescued(fun) do
    try do
      fun.()
    rescue
      exception -> exception
    end
  end

  defp id(x), do: x
end

defmodule EvalCase.RescueNamed do
  def run do
    [
      named(fn -> id(:a) + 1 end),
      named(fn -> elem(id({}), 0) end),
      named(fn -> {:ok, _} = id(:error) end),
      named(fn -> :erlang.error(%{__struct__: ArgumentError, __exception__: true, message: "custom"}) end),
      named(fn -> throw(:ball) end),
      erlang(fn -> id(:a) + 1 end),
      erlang(fn -> :erlang.error(:custom) end),
      erlang(fn -> :erlang.error(%{__struct__: ArgumentError, __exception__: true, message: "custom"}) end)
    ]
  end

  defp named(fun) do
    try do
      fun.()
    rescue
      ArithmeticError -> :arithmetic
      exception in [MatchError, ArgumentError] -> {:matched, exception}
    catch
      kind, reason -> {:caught, kind, reason}
    end
  end

  defp erlang(fun) do
    try do
      fun.()
    rescue
      exception in ErlangError -> {:erlang, exception}
    catch
      kind, reason -> {:caught, kind, reason}
    end
  end

  defp id(x), do: x
end

defmodule EvalCase.Catch do
  def run do
    [
      caught(fn -> throw({:ball, id(1)}) end),
      caught(fn -> exit(:shutdown) end),
      caught(fn -> id(:a) + 1 end),
      caught(fn -> :erlang.error({:custom, id(2)}) end),
      caught(fn -> :erlang.andalso(id(1), true) end),
      thrown(fn -> throw(:only) end),
      caught(fn -> thrown(fn -> exit(:passes) end) end),
      guarded(fn -> throw(1) end),
      guarded(fn -> throw(:a) end)
    ]
  end

  defp caught(fun) do
    try do
      fun.()
    catch
      kind, reason -> {kind, reason}
    end
  end

  defp thrown(fun) do
    try do
      fun.()
    catch
      value -> {:thrown, value}
    end
  end

  defp guarded(fun) do
    try do
      fun.()
    catch
      :throw, value when is_integer(value) -> {:integer, value}
      :throw, value -> {:other, value}
    end
  end

  defp id(x), do: x
end

defmodule EvalCase.TryElse do
  def run do
    [checked(id(1)), checked(id(:two)), checked_else_raises(id(3))]
  end

  defp checked(value) do
    try do
      value
    rescue
      _ -> :rescued
    else
      1 -> :one
      other when is_atom(other) -> {:atom, other}
    end
  end

  defp checked_else_raises(value) do
    try do
      try do
        value
      rescue
        _ -> :not_by_its_own_rescue
      else
        1 -> :one
      end
    rescue
      exception -> {:outer, exception}
    end
  end

  defp id(x), do: x
end

defmodule EvalCase.TryAfter do
  def run do
    [
      kept(fn -> :body end),
      replaced(fn -> :body end),
      replaced(fn -> id(:a) + 1 end),
      handled_then_after(fn -> id(:a) + 1 end)
    ]
  end

  defp kept(fun) do
    try do
      fun.()
    after
      :dropped
    end
  end

  defp replaced(fun) do
    try do
      try do
        fun.()
      after
        throw(:from_after)
      end
    catch
      kind, reason -> {kind, reason}
    end
  end

  defp handled_then_after(fun) do
    try do
      try do
        fun.()
      rescue
        _ -> :rescued
      after
        throw(:after_ran)
      end
    catch
      :throw, reason -> reason
    end
  end

  defp id(x), do: x
end

defmodule EvalCase.HandlerOrder do
  def run, do: ordered(fn -> id(:a) + 1 end)

  defp ordered(fun) do
    try do
      fun.()
    catch
      :error, _ -> :caught
    rescue
      _ -> :rescued
    end
  end

  defp id(x), do: x
end

defmodule EvalCase.NotHandled do
  def run do
    try do
      id(:a) + 1
    rescue
      MatchError -> :never
    catch
      :throw, _ -> :never
    end
  end

  defp id(x), do: x
end
