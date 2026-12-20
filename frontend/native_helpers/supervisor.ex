defmodule ExNative.Std.Supervisor do
  @moduledoc false

  def stop(supervisor), do: stop(supervisor, :normal, :infinity)
  def stop(supervisor, reason), do: stop(supervisor, reason, :infinity)
  def stop(supervisor, reason, timeout), do: GenServer.stop(supervisor, reason, timeout)

  def init(children, options) when is_list(children) and is_list(options) do
    strategy = Keyword.get(options, :strategy)
    if is_nil(strategy) do
      raise ArgumentError, "expected :strategy option to be given"
    else
      flags = %{strategy: strategy, intensity: Keyword.get(options, :max_restarts, 3),
                period: Keyword.get(options, :max_seconds, 5),
                auto_shutdown: Keyword.get(options, :auto_shutdown, :never)}
      {:ok, {flags, Enum.map(children, &init_child/1)}}
    end
  end

  defp init_child(child) when is_map(child) or tuple_size(child) == 6, do: child
  defp init_child(module) when is_atom(module), do: module.child_spec([])
  defp init_child({module, arg}) when is_atom(module), do: module.child_spec(arg)

  def child_spec(module, overrides) when is_atom(module),
    do: ExNative.Native.Supervisor.from_module(module, [], overrides)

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

  def missing_module(module, _arg, _overrides) do
    raise ArgumentError, "The module #{inspect(module)} was given as a child to a supervisor but it does not exist"
  end

  def missing_callback(module, _arg, _overrides) do
    raise ArgumentError, """
    The module #{inspect(module)} was given as a child to a supervisor
    but it does not implement child_spec/1.

    If you own the given module, please define a child_spec/1 function
    that receives an argument and returns a child specification as a map.
    For example:

        def child_spec(opts) do
          %{
            id: __MODULE__,
            start: {__MODULE__, :start_link, [opts]},
            type: :worker,
            restart: :permanent,
            shutdown: 500
          }
        end

    Note that "use Agent", "use GenServer" and so on automatically define
    this function for you.

    However, if you don't own the given module and it doesn't implement
    child_spec/1, instead of passing the module name directly as a supervisor
    child, you will have to pass a child specification as a map:

        %{
          id: #{inspect(module)},
          start: {#{inspect(module)}, :start_link, [arg1, arg2]}
        }

    See the Supervisor documentation for more information
    """
  end


  def prepared(child), do: child

  def init_prepared(children, options) do
    {:ok, {flags, _}} = Supervisor.init([], options)
    {:ok, {flags, Enum.map(children, fn {callback, arg} -> callback.(arg) end)}}
  end

  def from_module(module, arg, overrides) do
    case :erlang.function_exported(module, :child_spec, 1) do
      true -> Supervisor.child_spec(module.child_spec(arg), overrides)
      _ ->
        case :erlang.function_exported(module, :module_info, 0) do
          true -> missing_callback(module, arg, overrides)
          _ -> missing_module(module, arg, overrides)
        end
    end
  end

  def invalid_key(_child, _overrides, key) do
    raise ArgumentError, "unknown key #{inspect(key)} in child specification override"
  end
end

defmodule ExNative.Std.DynamicSupervisor do
  @moduledoc false

  def init(options) when is_list(options) do
    {:ok, %{strategy: Keyword.get(options, :strategy, :one_for_one),
            intensity: Keyword.get(options, :max_restarts, 3),
            period: Keyword.get(options, :max_seconds, 5),
            max_children: Keyword.get(options, :max_children, :infinity),
            extra_arguments: Keyword.get(options, :extra_arguments, [])}}
  end
end
