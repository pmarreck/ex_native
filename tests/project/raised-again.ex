defmodule RaisedAgain do
  # A rescue that raises another reason with the stack of the first error,
  # which it does not read otherwise.
  def main do
    caught(fn -> atom("text") end)
    caught(fn -> tuple([1, 2]) end)
    caught(fn -> thrown("text") end)
    caught(fn -> left("text") end)
    caught(fn -> chosen("text") end)
    caught(fn -> number("x") end)
    located("text")
    IO.puts("done")
  end

  # The same as exit reasons.
  def actor do
    main()
    watched(fn -> atom("text") end)
    watched(fn -> tuple([1, 2]) end)
    watched(fn -> thrown("text") end)
    watched(fn -> number("x") end)
    IO.puts("done")
  end

  def atom(value) do
    only(value)
  rescue
    FunctionClauseError -> :erlang.raise(:error, :function_clause, __STACKTRACE__)
  end

  def tuple(value) do
    only(value)
  rescue
    FunctionClauseError -> :erlang.raise(:error, {:refused, value}, __STACKTRACE__)
  end

  def thrown(value) do
    only(value)
  rescue
    FunctionClauseError -> :erlang.raise(:throw, :thrown, __STACKTRACE__)
  end

  def left(value) do
    only(value)
  rescue
    FunctionClauseError -> :erlang.raise(:exit, :left, __STACKTRACE__)
  end

  # One way raises it again, and the other one lets it go.
  def chosen(value) do
    only(value)
  rescue
    FunctionClauseError ->
      if System.argv() == [],
        do: :erlang.raise(:error, :chosen, __STACKTRACE__),
        else: :none
  end

  def number(text) do
    String.to_integer(text)
  rescue
    ArgumentError -> :erlang.raise(:error, :number, __STACKTRACE__)
  end

  def used(value) do
    only(value)
  rescue
    FunctionClauseError ->
      stack = __STACKTRACE__
      IO.puts(length(stack) > 1)
      :erlang.raise(:error, :used, stack)
  end

  # Erlang drops the line of the first frame if the handler only hands on the
  # stack, and keeps it if the handler looks at the stack. Here it always stays.
  def located(value) do
    used(value)
  catch
    :error, reason ->
      [{_, name, arguments, location} | _] = __STACKTRACE__
      IO.inspect({reason, name, arguments, Keyword.get(location, :line)})
  end

  def caught(fun) do
    fun.()
    IO.puts("no error")
  catch
    kind, reason ->
      [{module, name, arguments, _} | _] = __STACKTRACE__
      IO.inspect({kind, reason, module, name, arguments})
  end

  def watched(fun) do
    {pid, reference} = spawn_monitor(fun)

    receive do
      {:DOWN, ^reference, :process, ^pid, {reason, [{module, name, arguments, _} | _]}} ->
        IO.inspect({reason, module, name, arguments})

      {:DOWN, ^reference, :process, ^pid, reason} ->
        IO.inspect(reason)
    end
  end

  def only(value) when is_atom(value), do: value
end
