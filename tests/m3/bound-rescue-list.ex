defmodule NativeBoundRescueList do
  def main do
    mode = List.first(System.argv(), "ordinary")

    result =
      if mode === "first" or mode === "ordered-runtime" or mode === "raw" do
        ordered(mode)
      else
        both(mode)
      end

    IO.puts(result)
  end

  defp both(mode) do
    try do
      fail(mode)
    rescue
      error in [RuntimeError, ArgumentError] ->
        describe(error)
    catch
      :throw, :notice -> "caught throw"
    else
      "success" -> "returned"
    after
      IO.puts("cleanup")

      if mode === "cleanup" do
        raise "cleanup failed"
      end
    end
  end

  defp ordered(mode) do
    try do
      fail(mode)
    rescue
      ArgumentError -> "preceding rescue"
      error in [ArgumentError, RuntimeError] -> describe(error)
    catch
      :error, :badarith -> "caught arithmetic reason"
    after
      IO.puts("ordered cleanup")
    end
  end

  def mixed do
    mode = List.first(System.argv(), "arithmetic")

    result =
      try do
        fail(mode)
      rescue
        error in [ArithmeticError, RuntimeError, ArgumentError] -> describe(error)
      catch
        :error, :badarith -> "raw arithmetic catch"
      else
        "success" -> "returned"
      after
        IO.puts("mixed cleanup")
      end

    IO.puts(result)
  end

  def typed do
    mode = List.first(System.argv(), "assignment")

    try do
      fail_with_term(mode)
    rescue
      error in [CondClauseError, MatchError, CaseClauseError, KeyError] ->
        IO.inspect(error)
        IO.puts(Exception.message(error))
    after
      IO.puts("term cleanup")
    end
  end

  def shadowed do
    [mode, word] = System.argv()

    try do
      if mode == "runtime", do: raise(word), else: fail_with_term(mode)
    rescue
      MatchError ->
        IO.puts("preceding match rescue")

      error in [MatchError, RuntimeError] ->
        render = fn -> error.message end
        IO.puts(render.())
    after
      IO.puts("shadow cleanup")
    end
  end

  defp fail_with_term(mode) do
    IO.puts("term body")

    case mode do
      "assignment" ->
        {:ok, result} = term(mode)
        IO.puts(result)

      "case" ->
        case term(mode) do
          {:ok, result} -> IO.puts(result)
        end

      "cond" ->
        cond do
          mode === "ordinary" -> IO.puts("returned")
        end

      "key" ->
        IO.inspect(receiver(mode).key)

      _ ->
        IO.puts("returned")
    end
  end

  defp term("ordinary"), do: {:ok, "ordinary"}
  defp term(value), do: {:unexpected, value}

  defp receiver("ordinary"), do: %{key: 31}
  defp receiver(_), do: %{other: 47}

  def unadmitted do
    try do
      fail("arithmetic")
    rescue
      error in [ArithmeticError, UndefinedFunctionError] -> IO.puts(Exception.message(error))
    end
  end

  defp describe(error) do
    IO.puts(Exception.message(error))

    case error do
      %RuntimeError{message: message} -> "runtime " <> message
      %ArgumentError{message: message} -> "argument " <> message
      %ArithmeticError{message: message} ->
        IO.puts(error === %ArithmeticError{})
        "arithmetic " <> message
    end
  end

  defp fail(mode) do
    IO.puts("body")

    case mode do
      "runtime" -> raise "runtime café"
      "ordered-runtime" -> raise "ordered runtime café"
      "cleanup" -> raise "body failed"
      "argument" -> raise ArgumentError, "argument café"
      "first" -> raise ArgumentError, "first argument café"
      "throw" -> throw(:notice)
      "raw" -> div(9, denominator(mode))
      "unrelated" -> div(9, denominator(mode))
      "arithmetic" -> div(9, denominator(mode))
      _ -> "success"
    end
  end

  defp denominator("unrelated"), do: 0
  defp denominator("raw"), do: 0
  defp denominator("arithmetic"), do: 0
  defp denominator(_), do: 1
end
