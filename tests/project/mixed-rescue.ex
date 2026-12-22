defmodule MixedRescue do
  defp constructed(true), do: raise(ArithmeticError)
  defp constructed(false), do: raise(ArithmeticError, message: "custom arithmetic")

  defp catch_constructed(flag) do
    constructed(flag)
  rescue
    e in ArithmeticError -> {e.message, Exception.message(e)}
  end

  def run do
    for flag <- [true, false] do
      IO.inspect(argument(flag))
      IO.inspect(runtime(flag))
      IO.inspect(matched(flag))
      IO.inspect(cased(flag))
      IO.inspect(badmap(flag))
      IO.inspect(badfun(flag))
      IO.inspect(with_clause(flag))
      IO.inspect(try_clause(flag))
      IO.inspect(arithmetic(flag))
      IO.inspect(catch_constructed(flag))
      IO.inspect(system_limit(flag))
      IO.inspect(empty(flag))
      IO.inspect(regex(flag))
    end
    :ok
  end

  defp argument(flag) do
    if flag, do: :erlang.error(%ArgumentError{message: "custom argument"}), else: :erlang.error(:badarg)
  rescue
    e in ArgumentError -> {e.message, Exception.message(e)}
  end

  defp runtime(flag) do
    if flag, do: :erlang.error(%RuntimeError{message: "custom runtime"}), else: raise("native runtime")
  rescue
    e in RuntimeError -> {e.message, Exception.message(e)}
  end

  defp matched(flag) do
    if flag, do: :erlang.error(%MatchError{term: :structured}), else: :erlang.error({:badmatch, 42})
  rescue
    e in MatchError -> {e.term, Exception.message(e)}
  end

  defp cased(flag) do
    if flag, do: :erlang.error(%CaseClauseError{term: :structured}), else: :erlang.error({:case_clause, 42})
  rescue
    e in CaseClauseError -> {e.term, Exception.message(e)}
  end

  defp badmap(flag) do
    if flag, do: :erlang.error(%BadMapError{term: :structured}), else: :erlang.error({:badmap, 42})
  rescue
    e in BadMapError -> {e.term, Exception.message(e)}
  end

  defp badfun(flag) do
    if flag, do: :erlang.error(%BadFunctionError{term: :structured}), else: :erlang.error({:badfun, 42})
  rescue
    e in BadFunctionError -> {e.term, Exception.message(e)}
  end

  defp with_clause(flag) do
    if flag, do: :erlang.error(%WithClauseError{term: :structured}), else: :erlang.error({:else_clause, 42})
  rescue
    e in WithClauseError -> {e.term, Exception.message(e)}
  end

  defp try_clause(flag) do
    if flag, do: :erlang.error(%TryClauseError{term: :structured}), else: :erlang.error({:try_clause, 42})
  rescue
    e in TryClauseError -> {e.term, Exception.message(e)}
  end

  defp arithmetic(flag) do
    if flag, do: :erlang.error(%ArithmeticError{message: "custom"}), else: :erlang.error(:badarith)
  rescue
    e in ArithmeticError -> Exception.message(e)
  end

  defp system_limit(flag) do
    if flag, do: :erlang.error(%SystemLimitError{message: "custom limit"}), else: :erlang.error(:system_limit)
  rescue
    e in SystemLimitError -> Exception.message(e)
  end

  defp empty(flag) do
    if flag, do: :erlang.error(%Enum.EmptyError{message: "custom empty"}), else: Enum.max([])
  rescue
    e in Enum.EmptyError -> Exception.message(e)
  end

  defp regex(flag) do
    if flag, do: :erlang.error(%Regex.CompileError{message: "custom regex"}), else: Regex.compile!("(")
  rescue
    e in Regex.CompileError -> Exception.message(e)
  end
end
