defmodule NativeActorTupleSize do
  def main do
    [selection, mode, word] = System.argv()

    argument =
      case mode do
        "pair" -> {:pair, word}
        "empty" -> {}
        "binary" -> word
        "atom" -> :not_a_tuple
      end

    {pid, ref} =
      case selection do
        "direct" -> spawn_monitor(__MODULE__, :check_size, [argument])
        "wrapped" -> spawn_monitor(__MODULE__, :wrap_size, [argument])
      end

    receive do
      {:DOWN, ^ref, :process, ^pid,
       {:badarg,
        [
          {:erlang, :tuple_size, [^argument], [error_info: %{module: :erl_erts_errors}]},
          {__MODULE__, :check_size, 1, [file: _, line: line]} | callers
        ]}} when is_integer(line) ->
        IO.puts(line)

        case callers do
          [] -> IO.puts("no caller")
          [{__MODULE__, :wrap_size, 1, [file: _, line: caller]}] when is_integer(caller) ->
            IO.puts(caller)
        end

      {:DOWN, ^ref, :process, ^pid, :normal} -> IO.puts("normal")
      {:DOWN, ^ref, :process, ^pid, _reason} -> IO.puts("unexpected exit reason")
    after
      1000 -> raise "missing tuple size exit"
    end
  end

  def check_size(argument), do: IO.puts(tuple_size(argument))

  def wrap_size(argument) do
    size = check_size(argument)
    {size, argument}
  end
end
