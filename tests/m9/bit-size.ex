defmodule NativeActorBitSize do
  def main do
    [unit, selection, mode, word] = System.argv()
    builtin = case unit do
      "bits" -> :bit_size
      "bytes" -> :byte_size
    end

    argument =
      case mode do
        "binary" -> word
        "partial" -> <<5::3>>
        "atom" -> :not_a_bitstring
      end

    {pid, ref} =
      case selection do
        "direct" -> spawn_monitor(__MODULE__, :check_size, [unit, argument])
        "wrapped" -> spawn_monitor(__MODULE__, :wrap_size, [unit, argument])
      end

    receive do
      {:DOWN, ^ref, :process, ^pid,
       {:badarg,
        [
          {:erlang, ^builtin, [^argument], [error_info: %{module: :erl_erts_errors}]},
          {__MODULE__, :check_size, 2, [file: _, line: line]} | callers
        ]}} when is_integer(line) ->
        IO.puts(line)

        case callers do
          [] -> IO.puts("no caller")
          [{__MODULE__, :wrap_size, 2, [file: _, line: caller]}] when is_integer(caller) ->
            IO.puts(caller)
        end

      {:DOWN, ^ref, :process, ^pid, :normal} -> IO.puts("normal")
      {:DOWN, ^ref, :process, ^pid, _reason} -> IO.puts("unexpected exit reason")
    after
      1000 -> raise "missing bitstring size exit"
    end
  end

  def check_size(unit, argument) do
    case unit do
      "bits" -> IO.puts(bit_size(argument))
      "bytes" -> IO.puts(:erlang.byte_size(argument))
    end
  end

  def wrap_size(unit, argument) do
    size = check_size(unit, argument)
    {size, argument}
  end
end
