defmodule ExNative.Macros.ChildSpec do
  # Preserve the order in which values run, even for repeated keys.
  def overrides([], child), do: child
  def overrides([{key, value} | rest], child)
       when key in [:id, :start, :restart, :shutdown, :type, :modules, :significant] do
    updated = quote(do: Map.put(unquote(child), unquote(key), unquote(at_definition(value))))
    overrides(rest, updated)
  end

  def overrides(opts, child) do
    quote(do: Supervisor.child_spec(unquote(child), unquote(at_definition(opts))))
  end

  # A fragment evaluates the option in the using module before storing
  # child_spec/1. A value that happens to look like code remains data.
  defp at_definition(value) do
    {:unquote, [], [quote(do: Macro.escape(unquote(value)))]}
  end
end
