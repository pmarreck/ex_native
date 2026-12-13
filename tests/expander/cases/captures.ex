# Captures: by name and arity, local, remote, imported and inlined; with
# arguments in order, which name the function; and every other capture,
# an fn whose arguments the module's counter numbers across functions.
defmodule ExpanderCase.Captures do
  def named(mod) do
    {&helper/1, &Enum.map/2, &length/1, &:erlang.self/0, &mod.run/1, &is_atom/1}
  end

  def ordered, do: {&helper(&1), &Enum.zip(&1, &2), &elem(&1, &2)}

  def escaped(list) do
    {Enum.map(list, &(&1 * &1)), &{&2, [&1]}, &[&1, &2], &(&1).field, &Map.get(&1, :k)}
  end

  def nested(list), do: for(x <- list, do: Enum.map(x, &{x, &1}))

  # A tuple's arguments in order still make an fn: {} is a special form.
  # A receiver that is neither an alias nor a variable makes one too.
  def special, do: {&{&1, &2}, &helper(:mod).run/0}

  defp helper(x), do: x
end
