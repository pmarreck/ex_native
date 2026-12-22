defmodule ExNative.Std.Erlang.Logger do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}
  @compile {:no_warn_undefined, ExNative.Native.LoggerEvents}
  @compile {:no_warn_undefined, ExNative.Native.LoggerReports}

  def get_process_metadata, do: :erlang.get(:"$logger_metadata$")

  def set_process_metadata(metadata) when is_map(metadata) do
    :erlang.put(:"$logger_metadata$", metadata)
    :ok
  end

  def set_process_metadata(_metadata), do: :erlang.error(:badarg)

  def update_process_metadata(metadata) when is_map(metadata) do
    case get_process_metadata() do
      :undefined -> set_process_metadata(metadata)
      current when is_map(current) -> set_process_metadata(Map.merge(current, metadata))
    end
  end

  def update_process_metadata(_metadata), do: :erlang.error(:badarg)

  def unset_process_metadata do
    :erlang.erase(:"$logger_metadata$")
    :ok
  end

  def get_handler_config, do: ExNative.Native.LoggerHandlerController.configurations()
  def get_handler_config(id), do: ExNative.Native.LoggerHandlerController.get(id)
  def get_handler_ids, do: ExNative.Native.LoggerHandlerController.ids()
  def remove_handler(id), do: ExNative.Native.LoggerHandlerController.remove(id)

  def format_report(report), do: ExNative.Native.LoggerReports.report(report)
  def format_otp_report(report), do: ExNative.Native.LoggerReports.otp_report(report)

  def add_handler(id, _module, _options) when :erlang.not(is_atom(id)),
    do: {:error, {:invalid_id, id}}

  def add_handler(_id, module, _options) when :erlang.not(is_atom(module)),
    do: {:error, {:invalid_module, module}}

  def add_handler(_id, _module, options) when :erlang.not(is_map(options)),
    do: {:error, {:invalid_config, options}}

  def add_handler(id, module, options) do
    case validate_handler_entries(Map.to_list(options)) do
      :ok -> ExNative.Native.LoggerHandlerController.add(id, module, options)
      error -> error
    end
  end

  defp validate_handler_entries([]), do: :ok

  defp validate_handler_entries([{key, value} | rest]) do
    case validate_handler_entry(key, value) do
      :ok -> validate_handler_entries(rest)
      error -> error
    end
  end

  defp validate_handler_entry(:level, value), do: validate_entry(:level, value)
  defp validate_handler_entry(:filters, value), do: validate_entry(:filters, value)
  defp validate_handler_entry(:filter_default, value), do: validate_entry(:filter_default, value)
  defp validate_handler_entry(:formatter, {module, config}) when is_atom(module) do
    case :erlang.function_exported(module, :check_config, 1) do
      true -> validate_formatter_config(module, config)
      false -> :ok
    end
  end

  defp validate_handler_entry(:formatter, {module, _config}), do: {:error, {:invalid_module, module}}
  defp validate_handler_entry(:formatter, value), do: {:error, {:invalid_formatter, value}}
  defp validate_handler_entry(_key, _value), do: :ok

  defp validate_formatter_config(module, config) do
    try do
      :erlang.apply(module, :check_config, [config])
    catch
      kind, reason ->
        frames = :exnative_bif.caught_stack_prefix(__MODULE__, __STACKTRACE__)
        {:error, {:callback_crashed, {kind, reason, frames}}}
    else
      :ok -> :ok
      {:error, _reason} = error -> error
    end
  end

  def get_primary_config do
    {level, metadata, filter_default, filters} = read_primary()
    %{level: level, metadata: metadata, filter_default: filter_default, filters: filters}
  end

  # Elixir starts Logger at :debug. OTP's set_primary_config/1
  # replacement defaults to :notice when the level is omitted.
  defp read_primary, do: :exnative_bif.logger_primary_read({:debug, %{}, :log, []})

  for level <- [:emergency, :alert, :critical, :error, :warning, :notice, :info, :debug] do
    def unquote(level)(message), do: log(unquote(level), message)

    def unquote(level)(message_or_format, metadata_or_arguments),
      do: log(unquote(level), message_or_format, metadata_or_arguments)

    def unquote(level)(format, arguments, metadata),
      do: log(unquote(level), format, arguments, metadata)
  end

  # OTP's logging macro calls allow/2 before evaluating its arguments.
  # A report already admitted by the macro goes straight to the filters.
  # Location defaults have lower precedence than primary metadata.
  def macro_log(location, level, message), do: macro_log(location, level, message, %{})

  def macro_log(location, level, report, metadata) when is_map(report),
    do: macro_event(location, level, {:report, report}, metadata)

  def macro_log(location, level, format, arguments) when is_list(arguments),
    do: macro_log(location, level, format, arguments, %{})

  def macro_log(location, level, [entry | _] = report, metadata) when is_tuple(entry),
    do: macro_event(location, level, {:report, report}, metadata)

  def macro_log(location, level, text, metadata)
      when :erlang.orelse(is_binary(text), is_list(text)),
      do: macro_event(location, level, {:string, text}, metadata)

  def macro_log(location, level, format, arguments, metadata) when is_atom(format),
    do: macro_log(location, level, :erlang.atom_to_list(format), arguments, metadata)

  def macro_log(location, level, format, arguments, metadata)
      when :erlang.andalso(:erlang.orelse(is_binary(format), is_list(format)), is_list(arguments)),
      do: macro_event(location, level, {format, arguments}, metadata)

  defp macro_event(location, level, message, metadata)
      when :erlang.andalso(is_map(location), is_map(metadata)) do
    case read_primary() do
      {_, primary, filter_default, filters} when is_map(primary) ->
        ExNative.Native.LoggerEvents.dispatch(level, message, metadata,
          Map.merge(location, primary), filter_default, filters)

      _ -> :erlang.error(:badarg)
    end
  end

  def log(level, message), do: log(level, message, %{})

  def log(level, report, metadata) when :erlang.andalso(is_map(report), is_map(metadata)),
    do: log_event(level, {:report, report}, metadata)

  def log(level, [entry | _] = report, metadata)
      when :erlang.andalso(is_tuple(entry), is_map(metadata)),
      do: log_event(level, {:report, report}, metadata)

  def log(level, text, metadata)
      when :erlang.andalso(:erlang.orelse(is_binary(text), is_list(text)), is_map(metadata)),
      do: log_event(level, {:string, text}, metadata)

  def log(level, format, arguments) when is_list(arguments),
    do: log(level, format, arguments, %{})

  def log(level, format, arguments, metadata)
      when :erlang.andalso(is_atom(format), :erlang.andalso(is_list(arguments), is_map(metadata))),
      do: log_event(level, {:erlang.atom_to_list(format), arguments}, metadata)

  def log(level, format, arguments, metadata)
      when :erlang.andalso(:erlang.orelse(is_binary(format), is_list(format)),
             :erlang.andalso(is_list(arguments), is_map(metadata))),
      do: log_event(level, {format, arguments}, metadata)

  defp log_event(level, message, metadata) when is_atom(level) do
    {threshold, primary_metadata, filter_default, filters} = read_primary()

    case compare_levels(level, event_threshold(metadata, threshold)) do
      :lt ->
        :ok

      _ ->
        ExNative.Native.LoggerEvents.dispatch(level, message, metadata,
          primary_metadata, filter_default, filters)
    end
  end

  defp event_threshold(%{mfa: {module, _, _}}, default) when is_atom(module),
    do: Map.get(module_levels(), module, default)

  defp event_threshold(_metadata, default), do: default

  def allow(level, module) when is_atom(module) do
    report_policy(level, module) !== :skip
  end

  # Report admission uses the module override. Logger.Translator decides
  # whether to include state and client details from the primary level.
  defp report_policy(level, module) do
    {default, _, _, _} = read_primary()
    allowed = allow_rank(rank(level), rank(Map.get(module_levels(), module, default)))
    case {allowed, default} do
      {true, :debug} -> :debug
      {true, _} -> :summary
      _ -> :skip
    end
  end

  defp allow_rank(level, threshold)
       when :erlang.andalso(is_integer(level), :erlang.andalso(level > 0, level < 9)),
       do: level >= threshold

  def get_module_level, do: :lists.keysort(1, Map.to_list(module_levels()))

  def get_module_level(module) when is_atom(module), do: get_module_level([module])

  def get_module_level(modules) when is_list(modules) do
    for {module, _level} = pair <- get_module_level(), :lists.member(module, modules), do: pair
  end

  def set_module_level(module, level) when is_atom(module), do: set_module_level([module], level)

  def set_module_level(modules, level) do
    with true <- module_list?(modules),
         :ok <- validate_entry(:level, level) do
      :exnative_bif.logger_primary_transaction(fn ->
        levels = Enum.reduce(modules, module_levels(), fn module, acc -> Map.put(acc, module, level) end)
        :exnative_bif.logger_module_levels_write(levels)
      end)
    else
      false -> {:error, {:not_a_list_of_modules, modules}}
      error -> error
    end
  end

  def unset_module_level do
    :exnative_bif.logger_primary_transaction(fn -> :exnative_bif.logger_module_levels_write(%{}) end)
  end

  def unset_module_level(module) when is_atom(module), do: unset_module_level([module])

  def unset_module_level(modules) do
    case module_list?(modules) do
      true ->
        :exnative_bif.logger_primary_transaction(fn ->
          :exnative_bif.logger_module_levels_write(Map.drop(module_levels(), modules))
        end)

      false -> {:error, {:not_a_list_of_modules, modules}}
    end
  end

  defp module_levels, do: :exnative_bif.logger_module_levels_read(%{})

  defp module_list?([]), do: true
  defp module_list?([module | rest]) when is_atom(module), do: module_list?(rest)
  defp module_list?(_modules), do: false

  def set_primary_config(config), do: configure(config, :replace)

  def set_primary_config(key, value) do
    case validate_entry(key, value) do
      :ok ->
        :exnative_bif.logger_primary_transaction(fn ->
          :exnative_bif.logger_primary_write(replace_entry(read_primary(), key, value))
        end)

      error ->
        error
    end
  end

  def update_primary_config(config), do: configure(config, :merge)

  def add_primary_filter(id, filter) do
    entry = {id, filter}

    case validate_filters([entry]) do
      :ok ->
        :exnative_bif.logger_primary_transaction(fn ->
          {level, metadata, filter_default, filters} = read_primary()

          case :lists.keymember(id, 1, filters) do
            true -> {:error, {:already_exist, id}}
            false -> :exnative_bif.logger_primary_write({level, metadata, filter_default, [entry] ++ filters})
          end
        end)

      error ->
        error
    end
  end

  def remove_primary_filter(id) do
    :exnative_bif.logger_primary_transaction(fn ->
      {level, metadata, filter_default, filters} = read_primary()

      case take_filter(filters, id) do
        :missing -> {:error, {:not_found, id}}
        {:ok, remaining} ->
          :exnative_bif.logger_primary_write({level, metadata, filter_default, remaining})
      end
    end)
  end

  defp take_filter([], _id), do: :missing
  defp take_filter([{id, _} | rest], id), do: {:ok, rest}

  defp take_filter([entry | rest], id) do
    case take_filter(rest, id) do
      {:ok, remaining} -> {:ok, [entry | remaining]}
      :missing -> :missing
    end
  end

  def compare_levels(left, right) do
    case {rank(left), rank(right)} do
      {a, b} when :erlang.andalso(is_integer(a), is_integer(b)) -> compare_ranks(a, b)
      _ -> :erlang.error(:badarg)
    end
  end

  defp compare_ranks(a, b) when a > b, do: :gt
  defp compare_ranks(a, b) when a < b, do: :lt
  defp compare_ranks(_, _), do: :eq

  defp defaults, do: {:notice, %{}, :log, []}

  defp configure(config, mode) when is_map(config) do
    case validate_entries(Map.to_list(config)) do
      :ok ->
        :exnative_bif.logger_primary_transaction(fn ->
          {level, metadata, filter_default, filters} =
            case mode do
              :replace -> defaults()
              :merge -> read_primary()
            end

          :exnative_bif.logger_primary_write({
            Map.get(config, :level, level),
            Map.get(config, :metadata, metadata),
            Map.get(config, :filter_default, filter_default),
            Map.get(config, :filters, filters)
          })
        end)

      error ->
        error
    end
  end

  defp configure(config, _mode), do: {:error, {:invalid_config, config}}

  defp replace_entry({_, metadata, filter_default, filters}, :level, value),
    do: {value, metadata, filter_default, filters}

  defp replace_entry({level, _, filter_default, filters}, :metadata, value),
    do: {level, value, filter_default, filters}

  defp replace_entry({level, metadata, filter_default, _}, :filters, value),
    do: {level, metadata, filter_default, value}

  defp replace_entry({level, metadata, _, filters}, :filter_default, value),
    do: {level, metadata, value, filters}

  defp validate_entries([]), do: :ok

  defp validate_entries([{key, value} | rest]) do
    case validate_entry(key, value) do
      :ok -> validate_entries(rest)
      error -> error
    end
  end

  defp validate_entry(:level, level) do
    case rank(level) do
      :invalid -> {:error, {:invalid_level, level}}
      _ -> :ok
    end
  end

  defp validate_entry(:metadata, metadata) when is_map(metadata), do: :ok
  defp validate_entry(:filter_default, :log), do: :ok
  defp validate_entry(:filter_default, :stop), do: :ok
  defp validate_entry(:filter_default, value), do: {:error, {:invalid_filter_default, value}}
  defp validate_entry(:filters, filters), do: validate_filters(filters)
  defp validate_entry(key, value), do: {:error, {:invalid_primary_config, {key, value}}}

  defp validate_filters([]), do: :ok

  defp validate_filters([{id, {callback, _arg}} | rest])
       when :erlang.andalso(is_atom(id), is_function(callback, 2)),
       do: validate_filters(rest)

  defp validate_filters([entry | _rest]), do: {:error, {:invalid_filter, entry}}
  defp validate_filters(value), do: {:error, {:invalid_filters, value}}

  defp rank(:all), do: 0
  defp rank(:debug), do: 1
  defp rank(:info), do: 2
  defp rank(:notice), do: 3
  defp rank(:warning), do: 4
  defp rank(:error), do: 5
  defp rank(:critical), do: 6
  defp rank(:alert), do: 7
  defp rank(:emergency), do: 8
  defp rank(:none), do: 9
  defp rank(_), do: :invalid
end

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
end

defmodule ExNative.Native.LoggerHandlerController do
  @compile {:no_warn_undefined, ExNative.Native.LoggerEvents}
  @compile {:no_warn_undefined,
    [
      {:exnative_bif, :logger_handlers_read, 1},
      {:exnative_bif, :logger_handlers_write, 1},
      {:exnative_bif, :kernel_group_leader, 0},
      {:exnative_bif, :caught_stack_prefix, 2}
    ]}
  @moduledoc false

  # The controller owns mutations. Reads use the last published configuration
  # while the controller waits for a callback in a separate actor.
  def ids do
    {_configurations, order} = handler_snapshot()
    :lists.sort(order)
  end

  def configurations do
    {entries, order} = handler_snapshot()
    configurations =
      Enum.map(order, fn id ->
        {view, _remove, _log} = Map.fetch!(entries, id)
        view.()
      end)

    :lists.sort(&configuration_before?/2, configurations)
  end

  defp configuration_before?(%{id: left}, %{id: right})
       when :erlang.andalso(is_atom(left), is_atom(right)),
       do: left <= right

  def get(id) do
    case Map.fetch(handlers(), id) do
      {:ok, {view, _remove, _log}} -> {:ok, view.()}
      :error -> {:error, {:not_found, id}}
    end
  end

  def add(id, module, options) do
    config = Map.merge(%{
      id: id,
      module: module,
      level: :all,
      filters: [],
      filter_default: :log,
      formatter: {:logger_formatter, %{}}
    }, options)
    request = {:add_handler, id, module, config}
    case in_callback() do
      true -> recursive_request(request)
      false ->
        case Map.has_key?(handlers(), id) do
          true -> {:error, {:already_exist, id}}
          false ->
            add = adding(module)
            remove = removing(module)
            log = logging(module)
            filter = filtering(module)
            :ok = ensure_controller()
            call(fn -> install(id, module, config, add, remove, log, filter) end)
        end
    end
  end

  def remove(id) do
    case in_callback() do
      true -> recursive_request({:remove_handler, id})
      false ->
        case Map.fetch(handlers(), id) do
          :error -> {:error, {:not_found, id}}
          {:ok, {_view, remove, _log}} ->
            call(fn ->
              _ = remove.()
              {configurations, order} = handler_snapshot()
              :exnative_bif.logger_handlers_write({
                Map.delete(configurations, id),
                :lists.delete(id, order)
              })
            end)
        end
    end
  end

  defp in_callback, do: :erlang.get(:"$logger_cb_process") === true

  defp recursive_request(request), do: {:error, {:attempting_syncronous_call_to_self, request}}

  defp adding(module) do
    case :erlang.function_exported(module, :adding_handler, 1) do
      true -> :erlang.make_fun(module, :adding_handler, 1)
      false -> :none
    end
  end

  defp removing(module) do
    case :erlang.function_exported(module, :removing_handler, 1) do
      true -> :erlang.make_fun(module, :removing_handler, 1)
      false -> :none
    end
  end

  defp logging(module) do
    case :erlang.function_exported(module, :log, 2) do
      true -> :erlang.make_fun(module, :log, 2)
      false -> :none
    end
  end

  defp filtering(module) do
    case :erlang.function_exported(module, :filter_config, 1) do
      true -> :erlang.make_fun(module, :filter_config, 1)
      false -> :none
    end
  end

  defp filter_config(:none, config), do: config

  defp filter_config(callback, config) when is_function(callback, 1) do
    try do
      callback.(config)
    catch
      _kind, _reason -> config
    end
  end

  defp handler_snapshot, do: :exnative_bif.logger_handlers_read({%{}, []})

  defp handlers do
    {configurations, _order} = handler_snapshot()
    configurations
  end

  def dispatch(event) do
    {_configurations, order} = handler_snapshot()
    deliver(event, order)
  end

  defp deliver(_event, []), do: :ok

  defp deliver(event, [id | rest]) do
    case Map.fetch(handlers(), id) do
      {:ok, {_view, _remove, callback}} -> callback.(event)
      :error -> :ok
    end

    deliver(event, rest)
  end

  defp deliver(_event, _order), do: :erlang.error(:badarg)

  defp call(request), do: GenServer.call(__MODULE__, request, :infinity)

  @spec ensure_controller() :: atom()
  defp ensure_controller do
    case Process.whereis(__MODULE__) do
      nil ->
        case GenServer.start(__MODULE__, :ready, name: __MODULE__) do
          {:ok, _pid} -> :ok
          {:error, {:already_started, _pid}} -> :ok
        end
      _pid -> :ok
    end
  end

  def init(:ready) do
    true = :erlang.group_leader(:exnative_bif.kernel_group_leader(), self())
    {:ok, :ready}
  end

  def handle_call(mutation, _from, state) when is_function(mutation, 0),
    do: {:reply, mutation.(), state}

  defp install(id, module, config, add, remove, log, filter) do
    case invoke(add, config, {:ok, config}) do
      {:ok, accepted} ->
        case log do
          :none -> {:error, {:invalid_handler, {:function_not_exported, {module, :log, 2}}}}
          callback when is_function(callback, 2) ->
            view = fn -> filter_config(filter, accepted) end
            removal = fn -> invoke(remove, accepted, :ok) end
            log = fn event -> deliver_to_handler(event, accepted, callback) end
            {configurations, order} = handler_snapshot()
            :exnative_bif.logger_handlers_write({
              Map.put(configurations, id, {view, removal, log}),
              [id] ++ order
            })
        end
      {:error, reason} -> {:error, {:handler_not_added, reason}}
    end
  end

  defp deliver_to_handler(%{level: level} = event, config, callback) do
    case :logger.compare_levels(level, Map.fetch!(config, :level)) do
      :lt ->
        :ok

      _ ->
        filters = Map.get(config, :filters, [])
        default = Map.fetch!(config, :filter_default)

        case ExNative.Native.LoggerFilters.filter_event(event, filters, default) do
          :stop ->
            :ok

          {:log, filtered} ->
            visible = Map.drop(config, [:level, :filters, :filter_default, :handlers])
            callback.(filtered, visible)
        end
    end
  end

  defp deliver_to_handler(_event, _config, _callback), do: :erlang.error(:badarg)

  defp invoke(:none, _config, absent), do: absent

  defp invoke(callback, config, _absent) when is_function(callback, 1) do
    controller = self()
    token = make_ref()
    {worker, monitor} = spawn_monitor(fn ->
      :erlang.put(:"$logger_cb_process", true)
      result = invoke_callback(callback, config)
      send(controller, {:exnative_logger_handler_result, token, result})
    end)

    receive do
      {:exnative_logger_handler_result, ^token, result} ->
        Process.demonitor(monitor, [:flush])
        result

      {:DOWN, ^monitor, :process, ^worker, reason} ->
        {:error, {:logger_process_exited, worker, reason}}
    end
  end

  defp invoke_callback(callback, config) do
    try do
      callback.(config)
    catch
      kind, reason ->
        stacktrace = :exnative_bif.caught_stack_prefix(__MODULE__, __STACKTRACE__)
        failure = {kind, reason, stacktrace}
        :ok = ExNative.Native.LoggerEvents.callback_crashed(failure)
        {:error, {:callback_crashed, failure}}
    end
  end
end

defmodule ExNative.Native.LoggerFilters do
  @moduledoc false

  def filter_event(_event, [], :stop), do: :stop
  def filter_event(event, [], :log), do: {:log, event}

  def filter_event(event, [{_id, {callback, argument}} | rest], default) do
    case callback.(event, argument) do
      :stop -> :stop
      :ignore -> filter_event(event, rest, default)
      %{level: level, msg: _message, meta: metadata} = filtered
          when :erlang.andalso(is_atom(level), is_map(metadata)) ->
        filter_event(filtered, rest, :log)
    end
  end

  def filter_event(_event, _filters, _default), do: :erlang.error(:badarg)
end
