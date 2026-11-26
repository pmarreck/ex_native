defmodule NativeActorAtomBinary do
  def main do
    [selection, mode, word] = System.argv()

    value =
      case mode do
        "atom" -> :café
        "binary" -> word
        "tuple" -> {:invalid, word}
      end

    {pid, ref} =
      case selection do
        "direct" -> spawn_monitor(__MODULE__, :render_atom, [value])
        "wrapped" -> spawn_monitor(__MODULE__, :wrap_atom, [value])
        "binary-only" -> spawn_monitor(__MODULE__, :render_atom, [word])
      end

    receive do
      {:DOWN, ^ref, :process, ^pid,
       {:badarg,
        [
          {:erlang, :atom_to_binary, [^value], [error_info: %{module: :erl_erts_errors}]},
          {__MODULE__, :render_atom, 1, [file: _, line: line]} | callers
        ]}} when is_integer(line) ->
        IO.puts(line)

        case callers do
          [] -> IO.puts("no caller")

          [{__MODULE__, :wrap_atom, 1, [file: _, line: caller]}] when is_integer(caller) ->
            IO.puts(caller)
        end

      {:DOWN, ^ref, :process, ^pid, :normal} ->
        IO.puts("normal")

      {:DOWN, ^ref, :process, ^pid, _reason} ->
        IO.puts("unexpected exit reason")
    after
      1000 -> raise "missing atom conversion exit"
    end
  end

  def render_atom(value), do: IO.puts(Atom.to_string(value))

  def wrap_atom(value) do
    result = render_atom(value)
    {result, value}
  end
end
