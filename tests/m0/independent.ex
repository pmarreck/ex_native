defmodule Independent.Generator do
  defmacro generate do
    quote do
      def identity(value), do: value
    end
  end
end

defmodule Independent.Target do
  require Independent.Generator
  Independent.Generator.generate()
end

defmodule Independent.Main do
  alias Independent.Target, as: Selected

  def main do
    IO.puts(Selected.identity("from a macro"))
    IO.inspect(Selected)
    IO.inspect(Unregistered.Name)
  end
end
