# Imports: a whole module, a :only list and :only of functions, :except
# applied to what is already imported, Kernel's own imports narrowed in
# one function, a module of the file imported, captures of imported
# functions, and an import's expansion to its module.
defmodule ExpanderImportsHelpers do
  def triple(x), do: {x, x, x}
  def pair(x), do: {x, x}
  def _underscored(x), do: x
end

defmodule ExpanderImports do
  import Bitwise
  import ExpanderImportsHelpers, only: [triple: 1]

  def bitwise(a, b), do: {band(a, b), bor(a, b), a &&& b, bnot(a)}

  def helper(x), do: triple(x)

  def captured, do: {&band/2, &triple/1}

  def narrowed_kernel(x) do
    import Kernel, except: [length: 1]
    length(x)
  end

  def length(_list), do: :local

  def only_functions do
    import ExpanderImportsHelpers, only: :functions
    pair(1)
  end

  def except_list do
    import ExpanderImportsHelpers, except: [pair: 1]
    triple(2)
  end

  def returns_the_module, do: import(Bitwise, only: [bnot: 1])
end

# :except applies to what the module already imports, so pair/1 stays the
# module's own; a whole import leaves out the names that begin with an
# underscore, so _underscored/1 does too.
defmodule ExpanderImportsExcept do
  import ExpanderImportsHelpers, only: [triple: 1]

  def kept do
    import ExpanderImportsHelpers, except: []
    {triple(1), pair(2)}
  end

  def whole do
    import ExpanderImportsHelpers
    _underscored(3)
  end

  def pair(x), do: {:local, x}
  def _underscored(x), do: {:local, x}
end

defmodule ExpanderImportsQualified do
  import Kernel, only: [def: 2, defp: 2, +: 2]
  [Kernel.defp(first(value), do: value + 1)]
  Kernel.defp(second(value), do: first(value))
  def result, do: second(41)
end
