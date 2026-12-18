defmodule Finalize do
  defmacro __before_compile__(env) do
    quote do
      def result, do: {unquote(env.module), unquote(Module.defines?(env.module, {:replacement, 0})), unquote(Module.defines?(env.module, {:provided, 1}))}
    end
  end
end

defmodule Client do
  @before_compile Finalize
  def replacement, do: :first
  defoverridable replacement: 0
  def provided(x), do: x
  def main, do: IO.inspect(result())
end

defmodule FirstHook do
  defmacro __before_compile__(_) do
    quote do
      def first, do: 1
    end
  end
end

defmodule SecondHook do
  defmacro after_first(env) do
    seen = Module.defines?(env.module, {:first, 0}, :def)
    quote do
      def saw, do: unquote(seen)
    end
  end
end

defmodule Ordered do
  @before_compile FirstHook
  @before_compile {SecondHook, :after_first}
end
