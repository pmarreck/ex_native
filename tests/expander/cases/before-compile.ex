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

defmodule WrapCall do
  defmacro __before_compile__(_) do
    quote do
      defoverridable call: 2
      def call(conn, opts), do: {:hook, super(conn, opts)}
    end
  end
end

# A plug supplies its own wrapper before the error handler wraps it again.
defmodule WrappedPlug do
  def call(conn, opts), do: {conn, opts}
  defoverridable call: 2
  @before_compile WrapCall
  def call(conn, opts), do: {:local, super(conn, opts)}
  def main, do: call(:conn, :opts)
end

# Restoring the unused default also consumes a version. Every successive
# hook must get a fresh name, including two registrations of the same hook.
defmodule WrappedDefault do
  def call(conn, opts), do: {conn, opts}
  defoverridable call: 2
  @before_compile WrapCall
  @before_compile WrapCall
  def main, do: call(:conn, :opts)
end

defmodule ExpanderCase.GeneratedBlocks do
  defmacro __before_compile__(_env) do
    kind = :defp
    blocks =
      for {name, n} <- [first: 11, second: 31] do
        quote do
          Kernel.unquote(kind)(unquote(name)(value)) do
            value + unquote(n)
          end
          def generated(unquote(n)), do: unquote(name)(0)
        end
      end

    quote do
      unquote(blocks)
      def total, do: generated(11) + generated(31)
    end
  end
end

defmodule ExpanderCase.GeneratedClient do
  import Kernel, except: [defp: 2]
  @before_compile ExpanderCase.GeneratedBlocks
end

defmodule ExpanderCase.DefinitionResults do
  items = [
    Kernel.def(add(x, y \\ 2) when is_integer(x), do: x + y),
    def(plain, do: :ok),
    Kernel.defmacro(identity(x), do: x)
  ]
  @items items

  for n <- [1, 2] do
    def left(unquote(n)), do: unquote(n)
    def right(unquote(n)), do: unquote(n)
  end

  def results, do: @items
end
