# Rejected: a private definition of module_info/1, which Erlang defines in
# every module.
defmodule ExpanderRejectModuleInfoKey do
  defp module_info(key), do: key
end
