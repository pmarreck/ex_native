defmodule ExNative.Std.Supervisor do
  @moduledoc false

  def child_spec(child, overrides) when is_map(child) do
    Enum.reduce(overrides, child, fn
      {key, value}, spec when key in [:id, :start, :restart, :shutdown, :type, :modules, :significant] ->
        Map.put(spec, key, value)
      {key, _}, _ ->
        raise ArgumentError, "unknown key #{inspect(key)} in child specification override"
    end)
  end
end

defmodule ExNative.Native.Supervisor do
  @moduledoc false

  def from_module(module, arg, overrides) do
    Supervisor.child_spec(module.child_spec(arg), overrides)
  end

  def invalid_key(_child, _overrides, key) do
    raise ArgumentError, "unknown key #{inspect(key)} in child specification override"
  end
end
