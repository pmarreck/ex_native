defmodule BoundErlang do
  def run do
    for flag <- [true, false] do
      IO.inspect(original(flag))
      IO.inspect(normalized(flag))
      IO.inspect(caught(flag))
    end
    :ok
  end

  defp fail(flag) do
    if flag, do: :erlang.error(%ErlangError{original: :saved, reason: " (custom)"}), else: :erlang.error({:custom, 42})
  end

  defp original(flag) do
    fail(flag)
  rescue
    e in ErlangError -> {e.original, e.reason, Exception.message(e)}
  end

  defp normalized(flag) do
    if flag, do: :erlang.error(%MatchError{term: :explicit}), else: :erlang.error({:badmatch, 42})
  rescue
    e in ErlangError -> {:raw, e.__struct__, e.term, Exception.message(e)}
    e in MatchError -> {:explicit, e.term}
  end

  defp caught(flag) do
    fail(flag)
  catch
    :error, %ErlangError{original: value} -> {:explicit, value}
    :error, value -> {:raw, value}
  end
end

defmodule MissingOriginal do
  def run do
    for value <- [true, false] do
      IO.inspect(observe(value))
    end
    :ok
  end

  defp observe(value) do
    original(value)
  rescue
    e in KeyError -> {:missing, e.key, e.term.__struct__}
  end

  defp original(value) do
    if value, do: :erlang.error({:custom, 11}), else: :erlang.error({:badmatch, :bad})
  rescue
    e in ErlangError -> e.original
  end
end

defmodule RawClasses do
  def run do
    for reason <- [:badarg, :badarith, :cond_clause, :system_limit, :function_clause, :undef, :other] do
      IO.inspect(raw(reason))
    end
    IO.inspect(divide(0))
    IO.inspect(typed())
    :ok
  end

  defp raw(reason) do
    :erlang.error(reason)
  rescue
    e in ErlangError -> e.__struct__
  end

  defp divide(n) do
    div(2, n)
  rescue
    e in ErlangError -> e.__struct__
    ArithmeticError -> :wrong_clause
  end

  defp typed do
    :erlang.error({:badarg, "message"})
  rescue
    e in ErlangError -> e.__struct__
  end
end

defmodule ErlangRescue do
  def run do
    BoundErlang.run()
    MissingOriginal.run()
    RawClasses.run()
    IO.inspect({divide(0), condition(false), call(:other)})
    :ok
  end

  defp divide(n) do
    2 / n
  rescue
    e in ErlangError -> e.__struct__
    ArithmeticError -> :wrong_clause
  end

  defp condition(flag) do
    cond do
      flag -> :ok
    end
  rescue
    e in ErlangError -> e.__struct__
    CondClauseError -> :wrong_clause
  end

  defp only(:ok), do: :ok

  defp call(value) do
    only(value)
  rescue
    e in ErlangError -> e.__struct__
    FunctionClauseError -> :wrong_clause
  end
end
