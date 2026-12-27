defmodule ClauseArguments do
  # The first frame of a call that no clause takes holds its arguments.
  def main do
    one([1, 2])
    one("text")
    one({:tuple, 1.5, nil})
    one(12_345_678_901_234_567_890)
    two("a", %{b: 1})
    two([], ~c"text")
    none()
    deep({:bottom, 0})
    IO.inspect(counted([1]))
    rescued([1, 2])
    builtin()
    IO.puts("done")
  end

  # A native program also keeps a regex. A process could not send it on.
  def regexes do
    one(~r/a+/i)
    one(%{key: ~r/b/})
    main()
  end

  def one(value) do
    only_atom(value)
  rescue
    FunctionClauseError -> show(__STACKTRACE__)
  end

  def two(left, right) do
    both(left, right)
  rescue
    error in FunctionClauseError ->
      IO.inspect({error.module, error.function, error.arity})
      show(__STACKTRACE__)
  end

  # A stack that another function gets, from a call further down.
  def deep(value) do
    middle(value)
  catch
    :error, :function_clause -> show(__STACKTRACE__)
  end

  def middle(value), do: [bottom(value)]
  def bottom(value), do: {:ok, only_atom(value)}

  def none do
    empty(pick())
  rescue
    FunctionClauseError -> show(__STACKTRACE__)
  end

  def counted(value) do
    only_atom(value)
  rescue
    FunctionClauseError -> length(__STACKTRACE__) > 1
  end

  def rescued(value) do
    only_atom(value)
  rescue
    FunctionClauseError -> IO.puts("no stack")
  end

  def builtin do
    String.to_integer("x")
  rescue
    ArgumentError -> show(__STACKTRACE__)
  end

  defp show([{module, name, arguments, location} | _]) do
    IO.inspect({module, name, arguments, Keyword.get(location, :line)})
  end

  def pick, do: if(System.argv() == [], do: :other, else: :ok)
  def empty(:ok), do: :ok
  def only_atom(value) when is_atom(value), do: value
  def both(left, right) when is_atom(left) and is_atom(right), do: {left, right}
end
