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

  def unadmitted do
    try do
      fail("arithmetic")
    rescue
      error in [ArithmeticError, CondClauseError] -> IO.puts(Exception.message(error))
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
