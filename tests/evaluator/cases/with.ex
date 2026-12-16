# with: every clause matching, a value that does not match returned
# without else or matched by else, a guard, a bare expression between
# clauses, and an else that matches nothing, which raises.
defmodule EvalCase.WithMatch do
  def run, do: {all({:ok, 1}, {:ok, 2}), all({:ok, 1}, :error), all(:nope, {:ok, 2})}

  defp all(a, b) do
    with {:ok, x} <- a,
         doubled = x * 2,
         {:ok, y} <- b do
      {doubled, y}
    end
  end
end

defmodule EvalCase.WithElse do
  def run, do: {pick({:ok, 5}), pick({:ok, -5}), pick(:error), pick({:error, :why})}

  defp pick(value) do
    with {:ok, n} when n > 0 <- value do
      n
    else
      :error -> :plain_error
      {:error, reason} -> {:failed, reason}
      {:ok, n} -> {:not_positive, n}
    end
  end
end

defmodule EvalCase.WithClauseRaises do
  def run, do: check(:other)

  defp check(value) do
    with {:ok, n} <- value do
      n
    else
      {:error, _} -> :never
    end
  end
end
