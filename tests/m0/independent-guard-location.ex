defmodule DefinitionOrigin do
  defmacro __using__(_) do
    quote file: "/virtual/provider.ex", line: true do
      def source(n)
          when is_integer(n) and n > 0 do
        {n, __ENV__.file, __ENV__.line}
      end
    end
  end
end

defmodule OriginClient do
  use DefinitionOrigin
  def run, do: IO.inspect(source(9))
end
