defmodule ExNative.Std.Logger do
  @moduledoc false

  # Asks each handler module that exports filesync/1 to flush, as pinned
  # Logger.flush/0 does. Failures are ignored.
  def flush, do: flush_handlers(:logger.get_handler_config())

  defp flush_handlers([]), do: :ok

  defp flush_handlers([%{id: id, module: module} | rest]) when is_atom(module) do
    case sync_callback(module) do
      sync when is_function(sync, 1) ->
        try do
          sync.(id)
        catch
          _, _ -> :ok
        end

      :none ->
        :ok
    end

    flush_handlers(rest)
  end

  defp sync_callback(module) do
    case :erlang.function_exported(module, :filesync, 1) do
      true -> :erlang.make_fun(module, :filesync, 1)
      false -> :none
    end
  end

  def levels, do: [:error, :info, :debug, :emergency, :alert, :critical, :warning, :notice]

  def get_process_level(owner) when owner === self(), do: Process.get(:logger_level)

  def delete_process_level(owner) when owner === self() do
    _ = Process.delete(:logger_level)
    :ok
  end

  def put_module_level(modules, level), do: :logger.set_module_level(modules, level)
  def get_module_level(modules), do: :logger.get_module_level(modules)
  def delete_module_level(modules), do: :logger.unset_module_level(modules)
  def delete_all_module_levels, do: :logger.unset_module_level()

  def metadata do
    case :logger.get_process_metadata() do
      :undefined -> []
      current when is_map(current) -> Map.to_list(current)
    end
  end

  def metadata(entries) do
    case :logger.get_process_metadata() do
      :undefined ->
        reset_metadata(entries)

      current when is_map(current) ->
        merged =
          Enum.reduce(entries, current, fn
            {key, nil}, acc -> Map.delete(acc, key)
            {key, value}, acc -> Map.put(acc, key, value)
          end)

        :logger.set_process_metadata(merged)
    end
  end

  def reset_metadata, do: reset_metadata([])

  def reset_metadata(entries) do
    metadata =
      for {key, value} <- entries, value !== nil, into: %{} do
        {key, value}
      end

    :logger.set_process_metadata(metadata)
  end

  def level do
    %{level: level} = :logger.get_primary_config()
    level
  end

  def __do_log__(level, message_or_fun, metadata, location) do
    meta = to_meta_map(metadata)

    case message_or_fun do
      fun when is_function(fun, 0) ->
        case fun.() do
          {msg, extra} ->
            :logger.macro_log(location, level, msg, Map.merge(meta, to_meta_map(extra)))

          msg ->
            :logger.macro_log(location, level, msg, meta)
        end

      msg ->
        :logger.macro_log(location, level, msg, meta)
    end
  end

  defp to_meta_map(map) when is_map(map), do: map
  defp to_meta_map(list) when is_list(list), do: :maps.from_list(list)
end
