defmodule OverrideKeys do
  @overrides [run: 1]
  def run(n), do: n
  defoverridable @overrides
  def run(n), do: super(n + 1)

  selected = [run: 1] ++ [another: 1]
  def another(n), do: n * 2
  defoverridable selected
  def run(n), do: super(n * 2)
  def another(n), do: super(n + 3)
end

defmodule EvaluateOverrides do
  def run do
    IO.inspect({OverrideKeys.run(20), OverrideKeys.another(5)})
  end
end
