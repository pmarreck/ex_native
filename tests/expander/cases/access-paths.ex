defmodule ExpanderCase.AccessPaths do
  def read(x, key) do
    {get_in(x[key]), get_in(x.a), get_in(x.a.b), get_in(x[:a][key]), get_in(x.a[key].b)}
  end

  def pop(x, key) do
    {pop_in(x[key]), pop_in(x[:a][key]), pop_in(x.a[key]), pop_in(x[key].a[:b])}
  end
end
