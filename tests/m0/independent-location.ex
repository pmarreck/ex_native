defmodule DefineHere do
  defmacro __using__(_) do
    quote location: :keep do
      def site(x) do
        {x + 1, __ENV__.line}
      end
    end
  end

  defmacro implicit do
    quote generated: true do
      def hidden(x), do: x + 2
    end
  end
end

defmodule KeptDefinition do
  use DefineHere
  DefineHere.implicit()
  def run do
    {n, line} = site(4)
    IO.inspect({n, line, hidden(5)})
  end
end
