defmodule NativeWithFrameExpansion do
  defmacro distinct(mode, input, retry) do
    quote do
      if unquote(mode) == "first" do
        with :ok <- unquote(input) do
          :accepted
        else
          :retry -> :retried
        end
      else
        with :ok <- unquote(input) do
          :accepted
        else
          ^unquote(retry) -> :retried
        end
      end
    end
  end

  defmacro ambiguous(mode, input, first, second) do
    quote do
      if unquote(mode) == "first" do
        with :ok <- unquote(input) do
          :accepted
        else
          ^unquote(first) -> :retried
        end
      else
        with :ok <- unquote(input) do
          :accepted
        else
          ^unquote(second) -> :retried
        end
      end
    end
  end
end

defmodule NativeWithFrameIdentity do
  require NativeWithFrameExpansion

  def main do
    [kind, mode, first, second] = System.argv()
    input = {:payload, "café"}
    first = {:payload, first}
    second = {:payload, second}

    {pid, reference} =
      case kind do
        "distinct" -> spawn_monitor(__MODULE__, :distinct, [mode, input, first])
        "ambiguous" -> spawn_monitor(__MODULE__, :ambiguous, [mode, input, first, second])
      end

    receive do
      {:DOWN, ^reference, :process, ^pid, {{:else_clause, ^input}, [frame]}} -> print_frame(frame)
      {:DOWN, ^reference, :process, ^pid, :error} -> IO.puts("unresolved")
    after
      3_000 -> raise "missing with failure"
    end
  end

  def distinct(mode, input, retry) do
    NativeWithFrameExpansion.distinct(mode, input, retry)
  end

  def ambiguous(mode, input, first, second) do
    NativeWithFrameExpansion.ambiguous(mode, input, first, second)
  end

  defp print_frame({__MODULE__, name, arity, [file: file, line: line]})
       when is_integer(arity) and is_integer(line) and is_list(file) do
    IO.puts(Atom.to_string(name))
    IO.puts(arity)
    IO.puts(List.to_string(file))
    IO.puts(line)
  end
end
