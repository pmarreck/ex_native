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

  def put_process_level(owner, level) when owner === self() do
    _ = Process.put(:logger_level, normalize_level(level))
    :ok
  end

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
        # Keep the key set visible to the compiler. The last value for a
        # key wins here, including a nil that removes an existing entry.
        writes = to_meta_map(entries)
        merged =
          Enum.reduce(:maps.to_list(writes), Map.merge(current, writes), fn
            {key, nil}, acc -> Map.delete(acc, key)
            _, acc -> acc
          end)

        :logger.set_process_metadata(merged)
    end
  end

  def reset_metadata, do: reset_metadata([])

  def reset_metadata(entries) do
    # With no previous metadata nil entries are ignored before duplicate
    # keys are resolved. This differs from updating a process above.
    pairs = Enum.filter(entries, fn
      {_, value} -> value !== nil
      _ -> false
    end)
    :logger.set_process_metadata(:maps.from_list(pairs))
  end

  def level do
    %{level: level} = :logger.get_primary_config()
    level
  end

  def compare_levels(left, right) do
    :logger.compare_levels(normalize_level(left), normalize_level(right))
  end

  def __should_log__(level, module) do
    level = normalize_level(level)
    if :logger.allow(level, module), do: level, else: nil
  end

  # The deprecated alias applies to Elixir calls. Erlang's logger still
  # rejects it, including when setting a module's minimum level.
  defp normalize_level(:warn) do
    IO.warn("the log level :warn is deprecated, use :warning instead", [])
    :warning
  end

  defp normalize_level(level), do: level

  # bare_log is a function. Call arguments are evaluated eagerly, but
  # invoke a supplied zero-arity message function only for admitted events.
  def bare_log(level, message), do: bare_log(level, message, [])
  def bare_log(level, message, metadata) do
    level = normalize_level(level)
    case :logger.compare_levels(level, level()) do
      :lt -> :ok
      _ -> __do_log__(level, message, metadata, %{})
    end
  end

  def __do_log__(level, message_or_fun, metadata, location) do
    meta = to_meta_map(metadata)

    case message_or_fun do
      fun when is_function(fun, 0) ->
        case fun.() do
          {msg, extra} ->
            :logger.macro_log(location, level, msg, domain(Map.merge(meta, to_meta_map(extra))))

          msg ->
            :logger.macro_log(location, level, msg, domain(meta))
        end

      msg ->
        :logger.macro_log(location, level, msg, domain(meta))
    end
  end

  defp domain(%{domain: path} = meta) when is_list(path), do: Map.put(meta, :domain, [:elixir | path])
  defp domain(meta), do: Map.put(meta, :domain, [:elixir])

  defp to_meta_map(map) when is_map(map), do: map
  defp to_meta_map(list) when is_list(list), do: :maps.from_list(list)
end
