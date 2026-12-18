defmodule DefaultReply do
  defmacro __using__([]) do
    quote do
      @moduledoc false
      def reply(n), do: n + 1
      defoverridable reply: 1
    end
  end
end
defmodule Responder do
  use DefaultReply
  def reply(n), do: super(n) * 2
  def main, do: IO.inspect(reply(4))
end
