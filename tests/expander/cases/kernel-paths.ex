# Field, Access and mixed paths for the three Kernel update macros.
defmodule ExpanderCase.KernelPaths do
  def puts(m) do
    {put_in(m[:a], 1), put_in(m[:a][:b], 2), put_in(m[:a]["b"][:c], 3), put_in(m.a, 4), put_in(m.a.b, 5)}
  end

  def updates(m, f) do
    {update_in(m[:a], f), update_in(m[:a][:b], &(&1 + 1)), update_in(m.a, f), update_in(m.a.b, &(&1 * 2))}
  end

  def mixed(m) do
    {put_in(m.a[:b], 1), put_in(m[:a].b.c, 2)}
  end

  def mixed_updates(m, key, f) do
    {update_in(m.a[key].c, f), update_in(m[:a].b, &(&1 + 1))}
  end

  def read_and_update(m, key, f) do
    {get_and_update_in(m.a, f), get_and_update_in(m[:a][key], f),
     get_and_update_in(m.a[key].c, f), get_and_update_in(m[:a].b, fn _ -> :pop end)}
  end
end
