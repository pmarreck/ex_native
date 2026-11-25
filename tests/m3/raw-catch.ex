defmodule NativeRawCatch do
  def main do
    [mode, name] = System.argv()

    if mode == "protected" do
      try do
        IO.puts(failure(name))
      rescue
        RuntimeError -> IO.puts("rescued")
      catch
        :throw, :signal -> IO.puts("thrown")
        :exit, :signal -> IO.puts("exited")
        :error, reason -> IO.inspect(reason)
      after
        IO.puts("cleanup")
      end
    else
      try do
        IO.puts(failure(name))
      catch
        :throw, :signal -> IO.puts("thrown")
        :exit, :signal -> IO.puts("exited")
        :error, reason -> IO.inspect(reason)
      after
        IO.puts("cleanup")
      end
    end
  end

  def narrow do
    [name] = System.argv()

    try do
      IO.puts(failure(name))
    catch
      :error, {:case_clause, text} when is_binary(text) -> IO.puts("caught " <> text)
    after
      IO.puts("narrow cleanup")
    end
  end

  def dynamic do
    [name] = System.argv()

    try do
      IO.puts(failure(name))
    catch
      kind, reason when is_atom(kind) ->
        IO.puts(kind)
        IO.inspect(reason)
    end
  end

  defp failure("raised"), do: raise("explicit error")
  defp failure("argument"), do: raise(ArgumentError, "explicit argument")
  defp failure("thrown"), do: throw(:signal)
  defp failure("exited"), do: exit(:signal)
  defp failure("cond"), do: choose_cond("other")
  defp failure("function"), do: choose_clause("other")
  defp failure("division"), do: div(1, byte_size(""))
  defp failure("case"), do: choose_case("other")
  defp failure("assignment") do
    {:ok, value} = wrap("other")
    value
  end
  defp failure(value), do: value

  defp choose_cond(value) do
    cond do
      value == "known" -> :success
    end
  end

  defp choose_clause("known"), do: :success

  defp choose_case(value) do
    case value do
      "known" -> :success
    end
  end

  defp wrap("known"), do: {:ok, "known"}
  defp wrap(value), do: {:error, value}
end
