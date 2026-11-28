# Module.__info__/1 for a literal module, folded at compile time from the
# module the program uses, compared with BEAM's output (flake check
# stdlibNative): Elixir's Map, ExNative's own Keyword, whose exports match
# Elixir's, and a module of the program.
defmodule NativeModuleInfo do
  def visible(value), do: value
  defmacro shout(value), do: value
  defp hidden, do: :hidden

  def main do
    IO.inspect(Map.__info__(:functions) -- Keyword.__info__(:functions))
    IO.inspect(length(Keyword.__info__(:functions)) > 40)
    IO.inspect(Keyword.__info__(:macros))
    IO.inspect(NativeModuleInfo.__info__(:functions))
    IO.inspect(NativeModuleInfo.__info__(:macros))
    IO.inspect(hidden())
  end
end
