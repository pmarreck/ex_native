# A script whose one statement runs a function of a module it declares:
# the frontend compiles the module alone, with no wrapper module.
defmodule ExpanderScriptEntry do
  def main, do: :ok
end

ExpanderScriptEntry.main()
