defmodule PortableMacro do
  defmacro suffix(value) do
    quote do
      unquote(value) <> "!"
    end
  end
end

defmodule PortableMain do
  require PortableMacro

  def main do
    [text] = System.argv()
    IO.puts(PortableMacro.suffix(text))
  end
end
