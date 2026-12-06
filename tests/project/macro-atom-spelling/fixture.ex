defmodule NativeMacroAtomSpelling do
  def main do
    Enum.each([nil, true, :foo, :Foo, My.Module, Elixir.Elixir.A,
               :"with spaces", :"line\nbreak", :"::", :+, :"..", :"foo@bar",
               :écrire, :同じ, :"e\u0301", :"aб", :"🧪"], &formats/1)
    IO.inspect(problem(:key, "not an atom"))
    IO.inspect(problem(:invalid, :name))
    IO.puts("completed")
  end

  defp formats(name) do
    IO.inspect({
      Macro.inspect_atom(:literal, name),
      Macro.inspect_atom(:key, name),
      Macro.inspect_atom(:remote_call, name)
    })
  end

  defp problem(mode, name) do
    Macro.inspect_atom(mode, name)
  catch
    :error, reason -> reason
  end
end
