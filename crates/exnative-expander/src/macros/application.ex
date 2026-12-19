defmodule Application do
  defmacro __using__(_opts) do
    quote location: :keep do
      @behaviour Application
      @doc false
      def stop(_state), do: :ok
      defoverridable Application
    end
  end
end
