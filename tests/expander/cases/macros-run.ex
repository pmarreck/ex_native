# Macros run where they are called: a required module's, by an alias,
# and the module's own private one, their results expanded in the
# caller's place: quoted calls through the imports they saw, variables
# of the macro's context apart from the caller's, and arguments as the
# caller wrote them.
defmodule ExpanderCase.MacrosRun.Lib do
  defmacro twice(x), do: quote(do: unquote(x) * 2)
  defmacro const, do: 42
  defmacro pair(a, b), do: {a, b}
  defmacro evaluated do
    result = Code.eval_string("z = 9; a = 5; z = z - 1; a * z")
    Macro.escape(result)
  end
  defmacro library_values do
    {Integer.pow(-3, 3), :ordsets.size([1, 2, 4])}
  end
  defmacro intervals, do: Macro.escape({:intervals, 4..10//3, <<5::3>>})

  defmacro callback(expr) do
    node = {:unquote, [], [expr]}
    nested = {:quote, [], [[do: node]]}
    Macro.escape({:callback, [node, nested]}, unquote: true)
  end

  # Macro.expand follows a chain of calls at the root. A function
  # application's arguments must still be the caller's original syntax.
  defmacro classify(expr) do
    case Macro.expand(expr, __CALLER__) do
      value when is_integer(value) -> value + 1
      value when is_atom(value) -> value
      {:length, _, [{:@, _, _}]} -> :untouched
      _ -> :other
    end
  end

  defmacro hygienic(value) do
    quote do
      x = unquote(value)
      x + 1
    end
  end
end

defmodule ExpanderCase.MacrosRun do
  require ExpanderCase.MacrosRun.Lib, as: Lib

  defmacrop local_twice(x), do: quote(do: unquote(x) + unquote(x))

  def a, do: Lib.twice(21)
  def callback(value), do: Lib.callback(value + 1)
  def b, do: Lib.const()
  def c(y), do: Lib.pair(y, :atom)
  def d, do: Lib.hygienic(5)

  def e(x) do
    y = Lib.hygienic(x)
    {y, x}
  end

  def f, do: local_twice(3)

  @answer 9
  @items [1, 2]
  defmacrop identity(expr), do: expr
  def expanded do
    {Lib.classify(@answer), Lib.classify(identity(@answer)), Lib.classify(Lib.const()),
     Lib.classify(Lib), Lib.classify(__MODULE__), Lib.classify(length(@items))}
  end
  def items, do: @items
  def evaluated, do: Lib.evaluated()
  @large Integer.pow(3, 35)
  def library, do: {@large, Lib.library_values()}
  @limits -4..6//2
  def intervals, do: {@limits, Lib.intervals()}
end
