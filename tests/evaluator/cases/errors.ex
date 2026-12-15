# What code raises, as Erlang catches it: each module's run/0 raises once.
defmodule EvalCase.BadMatch do
  def run do
    {:ok, value} = id(:error)
    value
  end

  defp id(x), do: x
end

defmodule EvalCase.CaseClause do
  def run do
    case id(3) do
      1 -> :one
    end
  end

  defp id(x), do: x
end

defmodule EvalCase.CondClause do
  def run do
    x = id(3)

    cond do
      x == 1 -> :one
    end
  end

  defp id(x), do: x
end

defmodule EvalCase.FunctionClause do
  def run, do: only_one(2)

  defp only_one(1), do: :one
end

defmodule EvalCase.BadArith do
  def run, do: id(:a) + 1

  defp id(x), do: x
end

defmodule EvalCase.BadArg do
  def run, do: elem(id({1}), 5)

  defp id(x), do: x
end

defmodule EvalCase.BadKey do
  def run, do: id(%{a: 1}).b

  defp id(x), do: x
end

defmodule EvalCase.BadKeyUpdate do
  def run, do: %{id(%{a: 1}) | z: 1}

  defp id(x), do: x
end

defmodule EvalCase.BadMap do
  def run, do: id(5).field

  defp id(x), do: x
end

defmodule EvalCase.BadFun do
  def run, do: id(3).(1)

  defp id(x), do: x
end

defmodule EvalCase.Throw do
  def run, do: throw({:ball, id(1)})

  defp id(x), do: x
end

defmodule EvalCase.Exit do
  def run, do: exit(:shutdown)
end

defmodule EvalCase.ErlangError do
  def run, do: :erlang.error({:custom, [1]})
end
