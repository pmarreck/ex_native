defmodule NativeAtomBinary do
  def main do
    [input] = System.argv()

    try do
      IO.puts(Atom.to_string(selected(input)))
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end
  end

  def raw_catch do
    [input] = System.argv()

    try do
      IO.puts(Atom.to_string(selected(input)))
    catch
      :error, :badarg -> IO.puts("caught badarg")
    after
      IO.puts("cleanup")
    end
  end

  def inspect_dynamic, do: inspect_names(System.argv())

  defp inspect_names([]), do: :ok

  defp inspect_names([name | rest]) do
    atom = :erlang.list_to_atom(String.to_charlist(name))
    IO.puts(:erlang.atom_to_binary(atom))
    IO.inspect(atom)
    IO.inspect(%{atom => 1})
    IO.inspect([{atom, 1}])
    inspect_names(rest)
  end

  defp selected(input) do
    IO.puts("input evaluated")

    case input do
      "nil" -> nil
      "false" -> false
      "module" -> NativeAtomBinary
      "unicode" -> :café
      _ -> input
    end
  end
end
