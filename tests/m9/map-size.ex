defmodule NativeActorMapSize do
  def main do
    [selection, mode, word] = System.argv()

    value =
      case mode do
        "map" -> %{word: word}
        "atom" -> :not_a_map
        "binary" -> word
      end

    {pid, ref} =
      case selection do
        "direct" -> spawn_monitor(__MODULE__, :size, [value])
        "wrapped" -> spawn_monitor(__MODULE__, :wrapper, [value])
      end

    receive do
      {:DOWN, ^ref, :process, ^pid,
       {{:badmap, ^value},
        [
          {:erlang, :map_size, [^value], [error_info: %{module: :erl_erts_errors}]},
          {__MODULE__, :size, 1, [file: _, line: line]} | callers
        ]}} when is_integer(line) ->
        IO.puts(line)

        case callers do
          [] -> IO.puts("no caller")

          [{__MODULE__, :wrapper, 1, [file: _, line: caller]}] when is_integer(caller) ->
            IO.puts(caller)
        end

      {:DOWN, ^ref, :process, ^pid, :normal} -> IO.puts("normal")
      {:DOWN, ^ref, :process, ^pid, _reason} -> IO.puts("unexpected exit reason")
    after
      1000 -> raise "missing map size exit"
    end
  end

  def size(value), do: IO.puts(map_size(value))

  def wrapper(value) do
    size = size(value)
    {size, value}
  end
end
