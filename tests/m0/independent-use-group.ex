defmodule Used.Left do
  defmacro __using__(x) do
    quote do
      def left, do: unquote(x)
    end
  end
end

defmodule Used.Right do
  defmacro __using__(x) do
    quote do
      def right, do: unquote(x)
    end
  end
end

defmodule Used.Main do
  alias Used, as: U
  use U.{Left, Right}, "ok"
  def main, do: IO.inspect({left(), right()})
end
