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

defmodule ExpanderCase.EnvironmentMacro do
  defmacro imports do
    Macro.escape({__CALLER__.macros, __CALLER__.functions})
  end

  defmacro route(a, b), do: {a, b}
  def route(a), do: a

  defmacro caller_snapshot do
    keys = Macro.Env.vars(__CALLER__)
    found = Enum.all?(keys, fn key -> Macro.Env.has_var?(__CALLER__, key) end)
    Macro.escape({keys, found, __CALLER__.versioned_vars})
  end

  defmacro snapshot do
    quote do
      tmp = 12
      {tmp, __ENV__.versioned_vars, ExpanderCase.EnvironmentMacro.caller_snapshot(), binding()}
    end
  end
end

defmodule ExpanderCase.HygienicEnvironment do
  require ExpanderCase.EnvironmentMacro
  def original, do: ExpanderCase.EnvironmentMacro.imports()

  def filtered do
    import ExpanderCase.EnvironmentMacro, only: [route: 2]
    {route(1, 2), ExpanderCase.EnvironmentMacro.imports()}
  end

  def both do
    import ExpanderCase.EnvironmentMacro, except: [snapshot: 0, caller_snapshot: 0]
    {route(:ok), route(1, 2), imports()}
  end

  def run(tmp) do
    {tmp, ExpanderCase.EnvironmentMacro.snapshot(), ExpanderCase.EnvironmentMacro.snapshot()}
  end
end
