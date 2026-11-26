defmodule NativeActorTupleElement do
  def main do
    [selection, mode, word] = System.argv()
    value =
      case mode do
        "tuple" -> {:pair, word}
        "atom" -> :not_a_tuple
        "binary" -> word
      end

    {pid, ref} =
      case selection do
        "direct" -> spawn_monitor(__MODULE__, :fetch_element, [value])
        "wrapped" -> spawn_monitor(__MODULE__, :wrap_element, [value])
      end

    receive do
      {:DOWN, ^ref, :process, ^pid,
       {:badarg,
        [
          {:erlang, :element, [2, ^value], [error_info: %{module: :erl_erts_errors}]},
          {__MODULE__, :fetch_element, 1, [file: _, line: line]} | callers
        ]}} when is_integer(line) ->
        IO.puts(line)

        case callers do
          [] -> IO.puts("no caller")

          [{__MODULE__, :wrap_element, 1, [file: _, line: caller]}] when is_integer(caller) ->
            IO.puts(caller)
        end

      {:DOWN, ^ref, :process, ^pid, :normal} -> IO.puts("normal")
      {:DOWN, ^ref, :process, ^pid, _reason} -> IO.puts("unexpected exit reason")
    after
      1000 -> raise "missing tuple element exit"
    end
  end

  def fetch_element(value), do: IO.puts(elem(value, 1))

  def wrap_element(value) do
    element = fetch_element(value)
    {element, value}
  end

  def short_tuple do
    value = if List.first(System.argv()) == "pair", do: {:pair, 2}, else: {:single}
    elem(value, 1)
  end
end
