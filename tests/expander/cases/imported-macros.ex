# Macros of a module the file defines, imported: all of its functions and
# macros, only one macro, only its macros, and its own if/2 in place of
# Kernel's, as ExNative's standard library imports its conditionals; a
# macro that reads its caller's context, called in a guard and in a body.
defmodule ExpanderCase.ImportedMacros.Defs do
  defmacro twice(x), do: quote(do: unquote(x) * 2)

  defmacro if(condition, do: yes, else: no) do
    quote do
      case unquote(condition) do
        false -> unquote(no)
        nil -> unquote(no)
        _ -> unquote(yes)
      end
    end
  end

  defmacro small(x) do
    case __CALLER__.context do
      :guard -> quote(do: is_integer(unquote(x)) and unquote(x) < 10)
      _ -> quote(do: unquote(x) < 10)
    end
  end

  def plain(x), do: x + 1
end

defmodule ExpanderCase.ImportedMacros.All do
  import ExpanderCase.ImportedMacros.Defs
  def f(x), do: twice(plain(x))
end

defmodule ExpanderCase.ImportedMacros.Only do
  import ExpanderCase.ImportedMacros.Defs, only: [twice: 1]
  def f(x), do: twice(x + 1)
end

defmodule ExpanderCase.ImportedMacros.OnlyMacros do
  import ExpanderCase.ImportedMacros.Defs, only: :macros
  def f(x) when small(x), do: twice(x)
  def f(x), do: small(x)
end

defmodule ExpanderCase.ImportedMacros.Conditionals do
  import Kernel, except: [if: 2]
  import ExpanderCase.ImportedMacros.Defs, only: [if: 2]
  def f(x), do: if(x, do: :yes, else: :no)
end
