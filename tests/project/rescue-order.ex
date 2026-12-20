defmodule RescueOrder do
  def run do
    for flag <- [true, false] do
      IO.inspect({matched(flag), boolean(flag), arithmetic(flag), condition(flag), bad_map(flag), arg(flag)})
      IO.inspect({key(flag), typed(flag), specific_first(flag), raw_catch(flag)})
    end
    :ok
  end

  defp matched(flag) do
    if flag, do: :erlang.error(%MatchError{term: :structured}), else: :erlang.error({:badmatch, 1})
  rescue
    ErlangError -> :raw
    MatchError -> :explicit
  end

  defp boolean(flag) do
    if flag, do: :erlang.error(%BadBooleanError{term: 2, operator: :and}), else: :erlang.error({:badbool, :or, 2})
  rescue
    ErlangError -> :raw
    BadBooleanError -> :explicit
  end

  defp arithmetic(flag) do
    if flag, do: :erlang.error(%ArithmeticError{}), else: :erlang.error(:badarith)
  rescue
    ErlangError -> :raw
    ArithmeticError -> :explicit
  end

  defp condition(flag) do
    if flag, do: :erlang.error(%CondClauseError{}), else: :erlang.error(:cond_clause)
  rescue
    ErlangError -> :raw
    CondClauseError -> :explicit
  end

  defp bad_map(flag) do
    if flag, do: :erlang.error(%BadMapError{term: :x}), else: :erlang.error({:badmap, 3})
  rescue
    ErlangError -> :raw
    BadMapError -> :explicit
  end

  defp arg(flag) do
    if flag, do: :erlang.error(%ArgumentError{message: "test"}), else: :erlang.error(:badarg)
  rescue
    ErlangError -> :raw
    ArgumentError -> :explicit
  end

  defp key(flag) do
    if flag, do: :erlang.error(%KeyError{key: :k}), else: :erlang.error({:badkey, :k})
  rescue
    ErlangError -> :raw
    KeyError -> :explicit
  end

  defp typed(flag) do
    if flag, do: :erlang.error(%CaseClauseError{term: 12}), else: :erlang.error({:case_clause, :raw})
  rescue
    ErlangError -> :raw
    e in CaseClauseError -> e.term
  end

  defp specific_first(flag) do
    if flag, do: :erlang.error(%BadMapError{term: :structured}), else: :erlang.error({:badmap, 34})
  rescue
    e in BadMapError -> e.term
    ErlangError -> :wrong_clause
  end

  defp raw_catch(flag) do
    if flag, do: :erlang.error(:badarith), else: :erlang.error(:undef)
  catch
    :error, reason -> reason
  end
end
