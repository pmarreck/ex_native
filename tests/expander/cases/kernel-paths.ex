# Kernel's put_in and update_in over Access paths of one and more keys,
# over map fields, and put_in over paths of both, as ExNative's own
# Kernel runs them.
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
end
