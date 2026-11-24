defmodule NativeSigils do
  defmacro sigil_UP({:<<>>, _, [text]}, []) when is_binary(text) do
    String.upcase(text)
  end
end

defmodule NativeSigil do
  import NativeSigils, only: [sigil_UP: 2]

  def main, do: IO.puts(~UP[café])
end
