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
