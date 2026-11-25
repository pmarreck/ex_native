defmodule NativeActorListLength do
  def main do
    [selection, mode, word] = System.argv()

    list =
      case mode do
        "proper" -> [word]
        "improper" -> [word | :tail]
        "tuple" -> {:not_a_list, word}
      end

    {pid, ref} =
      case selection do
        "direct" -> spawn_monitor(__MODULE__, :check_length, [list])
        "wrapped" -> spawn_monitor(__MODULE__, :wrap_length, [list])
      end

    receive do
      {:DOWN, ^ref, :process, ^pid,
       {:badarg,
        [
          {:erlang, :length, [^list], [error_info: %{module: :erl_erts_errors}]},
          {__MODULE__, :check_length, 1, [file: _, line: line]} | callers
        ]}} when is_integer(line) ->
        IO.puts(line)
        case callers do
          [] -> IO.puts("no caller")
          [{__MODULE__, :wrap_length, 1, [file: _, line: caller]}] when is_integer(caller) ->
            IO.puts(caller)
        end

      {:DOWN, ^ref, :process, ^pid, :normal} -> IO.puts("normal")
      {:DOWN, ^ref, :process, ^pid, _reason} -> IO.puts("unexpected exit reason")
    after
      1000 -> raise "missing typed list length exit"
    end
  end

  def check_length(list), do: length(list)

  def wrap_length(list) do
    length = check_length(list)
    {length, list}
  end
end
