defmodule Doubler do
  def double(x), do: x * 2
end

defmodule Shouter do
  def double(x), do: String.upcase(x) <> "!"
end

# `mod.double(x)` resolves statically when every call passes a literal
# module, directly or through another function's parameter.
defmodule Dispatch do
  def run(mod, x), do: mod.double(x)
  def twice(mod, x), do: run(mod, run(mod, x))

  def demo do
    IO.inspect(run(Doubler, 21))
    IO.inspect(twice(Doubler, 5))
    IO.inspect(run(Shouter, "hi"))
    IO.inspect(:erl_helper.call_double(Doubler, 4))
  end

  def computed_list, do: hd([Doubler]).double(1)
  def computed, do: String.to_existing_atom(hd(System.argv())).double(1)
end
