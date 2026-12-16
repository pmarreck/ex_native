# The environment as a whole and fields resolved at their use sites.
defmodule ExpanderCase.Environment do
  alias String, as: Text
  import List, only: [first: 1]

  def env(x) do
    y = x
    {Text.length(y), first([x]), __ENV__}
  end

  def fields(a) do
    {a, __ENV__.line, __ENV__.module, __ENV__.function, __ENV__.file,
     __ENV__.aliases, __ENV__.requires, __ENV__.versioned_vars}
  end
end

defmodule ExpanderCase.OtherEnvironment do
  def modules, do: __ENV__.context_modules
end
