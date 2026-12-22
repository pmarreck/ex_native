defmodule RepeatedFailure do
  def run do
    IO.inspect(observe(:same))
    IO.inspect(observe(:replace))
    IO.inspect(observe(:change))
    IO.inspect(bound_argument())
    IO.inspect(indirect(ArgumentError, ArgumentError))
    IO.inspect(computed())
    IO.inspect(first_raise(RuntimeError, RuntimeError))
    IO.inspect(text("variable text"))
    ViaCustom.run()
    IO.inspect(ViaCustom.literal())
    IO.inspect(ViaCustom.user())
  end

  defp observe(mode) do
    again(mode)
  rescue
    e in RuntimeError -> {:runtime, e.message, top(__STACKTRACE__)}
    e in ArgumentError -> {:argument, e.message, top(__STACKTRACE__)}
  end

  defp top([{module, function, arity, location} | _]) do
    {module, function, arity, location[:line]}
  end

  defp again(mode) do
    original()
  rescue
    error in RuntimeError ->
      case mode do
        :same -> reraise error, __STACKTRACE__
        :replace -> reraise "replacement", __STACKTRACE__
        _ ->
          stack = __STACKTRACE__
          reraise ArgumentError, [message: "changed"], stack
      end
  end

  defp original, do: raise("original")

  defp first_raise(module, data) do
    raise module
  rescue
    e in RuntimeError -> {data, e.message, top(__STACKTRACE__)}
  end

  defp text(message) do
    raise message
  rescue
    e in RuntimeError -> e.message
  end

  defp choose_exception do
    IO.puts("selected exception")
    RuntimeError
  end

  defp computed do
    try do
      original()
    rescue
      _ in RuntimeError -> reraise choose_exception(), __STACKTRACE__
    end
  rescue
    e in RuntimeError -> {e.message, top(__STACKTRACE__)}
  end

  # Only the first argument selects a module, even when the data is equal.
  defp indirect(module, data) do
    via_module(module)
  rescue
    e in ArgumentError -> {data, e.message, top(__STACKTRACE__)}
  end

  defp via_module(module) do
    original()
  rescue
    _ in RuntimeError -> reraise module, __STACKTRACE__
  end

  # Reading the message must not consume the caught error before its stack.
  defp bound_argument do
    raise ArgumentError, "direct"
  rescue
    error in ArgumentError -> {error.message, top(__STACKTRACE__)}
  end
end

defmodule CustomFailure do
  defexception message: "from custom failure", detail: nil
end

defmodule ViaCustom do
  def literal do
    raise ArgumentError
  rescue
    e in ArgumentError -> {e.message, first(__STACKTRACE__)}
  end

  def user do
    raise CustomFailure
  rescue
    e in CustomFailure -> {e.message, first(__STACKTRACE__)}
  end

  def wrapped(error) do
    raise error
  rescue
    e in CustomFailure -> {e.detail, first(__STACKTRACE__)}
  end

  def run do
    IO.inspect(wrapped(%CustomFailure{detail: ArgumentError}))
    try do
      again(CustomFailure)
    rescue
      e in CustomFailure -> IO.inspect({e.message, first(__STACKTRACE__)})
    end
  end

  defp first([{module, name, arity, _} | _]), do: {module, name, arity}

  defp again(owner) do
    raise "source"
  rescue
    _ in RuntimeError -> reraise owner, __STACKTRACE__
  end
end

defmodule NotCurrent do
  def fabricated do
    raise "first"
  rescue
    error in RuntimeError -> reraise error, []
  end

  def stale do
    raise "first"
  rescue
    _ in RuntimeError ->
      prior = __STACKTRACE__
      try do
        raise "second"
      rescue
        _ in RuntimeError -> reraise ArgumentError, [message: "third"], prior
      end
  end
end
