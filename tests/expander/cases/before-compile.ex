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
