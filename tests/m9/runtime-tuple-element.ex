defmodule NativeRuntimeTupleElement do
  def main do
    [kind, index] = System.argv()
    IO.inspect(elem(observe_tuple(value(kind)), observe_index(String.to_integer(index))))
  end

  def handled do
    [handler, kind, index] = System.argv()

    if handler == "rescue" do
      try do
        IO.inspect(elem(observe_tuple(value(kind)), observe_index(String.to_integer(index))))
      rescue
        error in ArgumentError -> IO.puts(Exception.message(error))
      end
    else
      try do
        IO.inspect(elem(observe_tuple(value(kind)), observe_index(String.to_integer(index))))
      catch
        :error, :badarg -> IO.puts("caught badarg")
      end
    end
  end

  def monitored do
    [selection, kind, index_text, position_text] = System.argv()
    operand = value(kind)
    index = String.to_integer(index_text)
    position = String.to_integer(position_text)

    {pid, ref} =
      case selection do
        "direct" -> spawn_monitor(__MODULE__, :fetch_element, [operand, index])
        "wrapped" -> spawn_monitor(__MODULE__, :wrap_element, [operand, index])
      end

    receive do
      {:DOWN, ^ref, :process, ^pid,
       {:badarg,
        [
          {:erlang, :element, [^position, ^operand], [error_info: %{module: :erl_erts_errors}]},
          {__MODULE__, :fetch_element, 2, [file: _, line: line]} | callers
        ]}} when is_integer(line) ->
        IO.puts(line)

        case callers do
          [] -> IO.puts("no caller")

          [{__MODULE__, :wrap_element, 2, [file: _, line: caller]}] when is_integer(caller) ->
            IO.puts(caller)
        end

      {:DOWN, ^ref, :process, ^pid, :normal} ->
        IO.puts("normal")

      {:DOWN, ^ref, :process, ^pid, _reason} ->
        IO.puts("unexpected exit reason")
    after
      1000 -> raise "missing runtime tuple element exit"
    end
  end

  def fetch_element(operand, index), do: IO.inspect(elem(observe_tuple(operand), observe_index(index)))

  def wrap_element(operand, index) do
    result = fetch_element(operand, index)
    {result, operand}
  end

  defp value("tuple"), do: {:first, "café", 27}
  defp value("empty"), do: {}
  defp value(_), do: "not tuple"

  defp observe_tuple(value) do
    IO.puts("tuple")
    value
  end

  defp observe_index(value) do
    IO.puts("index")
    value
  end
end
