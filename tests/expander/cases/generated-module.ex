defmodule GeneratedSpec do
  defmacro __using__(_) do
    quote generated: true do
      @type token :: integer()
      @opaque handle(t) :: {t, token()}
      @callback read(handle(atom())) :: token()
      @optional_callbacks read: 1
      @spec identity(token()) :: token()
      def identity(value), do: value
      defmodule Nested do
        @spec token() :: :ok
        def token, do: :ok
      end
      defmodule Problem do
        defexception [:message]
      end
    end
  end
end

defmodule GeneratedClient do
  use GeneratedSpec
  def run do
    IO.inspect({identity(15), Nested.token()})
    IO.puts(Problem.message(Problem.exception("completed")))
  end
end
