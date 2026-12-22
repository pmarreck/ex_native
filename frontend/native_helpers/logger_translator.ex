defmodule ExNative.Std.Logger.Translator do
  @moduledoc false

  # OTP names the event in label on structured Logger reports. Dedicated
  # termination formatters must run before the unknown-label skip rule.
  def translate(minimum, _, :report, {:logger, %{label: {:gen_server, :terminate}} = report}),
    do: server_report(minimum, report)
  def translate(_, _, :report, {:logger, %{label: {:gen_event, :terminate}}}), do: unsupported()
  def translate(_, _, :report, {:logger, %{label: {:gen_statem, :terminate}}}), do: unsupported()
  def translate(_, _, :report, {:logger, %{label: _}}), do: :skip
  def translate(_, :debug, :report, {:logger, [{:formatter_error, _} | data]}) do
    case Keyword.get(data, :caught) do
      {:throw, {:error, _, _}, _} -> unsupported()
      _ -> :none
    end
  end

  def translate(_, _, :report, {{:application_controller, :progress}, [application: app, started_at: node]}) do
    started(app, node)
  end

  def translate(_, :info, :report, {:progress, [application: app, started_at: node]}) do
    started(app, node)
  end

  def translate(_, _, :report, {{:application_controller, :exit},
      [application: app, exited: reason, type: _]}) do
    exited(app, reason)
  end

  def translate(_, :info, :report, {:std_info, [application: app, exited: reason, type: _]}) do
    exited(app, reason)
  end

  def translate(_, _, :report, {{:proc_lib, :crash}, _}), do: unsupported()
  def translate(_, _, :report, {{:supervisor, _}, _}), do: unsupported()
  def translate(_, :error, :report, {{Task.Supervisor, :terminating},
      %{name: _, starter: _, function: _, args: _, reason: _, process_label: _}}), do: unsupported()
  def translate(_, :error, :report, {{:error_logger, :error_report}, _}), do: unsupported()
  def translate(_, :error, :report, {:supervisor_report, _}), do: unsupported()
  def translate(_, :error, :report, {:crash_report, _}), do: unsupported()
  def translate(_, :info, :report, {:progress, [{:supervisor, _} | _]}), do: unsupported()

  def translate(_, :error, :format, {~c"** Generic server " ++ _, [_, _, _, _ | _]}), do: unsupported()
  def translate(_, :error, :format, {~c"Error in process " ++ _, [_, _, {_, _}]}), do: unsupported()
  def translate(_, :error, :format, {~c"Error in process " ++ _, [_, {_, _}]}), do: unsupported()

  def translate(_, _, _, _), do: :none

  defp server_report(minimum, %{name: name, client_info: client, reason: reason,
      last_message: last, state: state} = report) do
    options = Application.fetch_env!(:logger, :translator_inspect_opts)
    stop = ["\n** (stop) " | exit_text(reason)]
    label = server_label(report, options)
    message = ["GenServer ", inspect(name), " terminating", stop, label,
      "\nLast message", sender(client), ": ", display(last, options)]
    meta = [{:crash_reason, {reason, []}} | registered(name)]
    case minimum do
      :debug -> {:ok, [message, "\nState: ", display(state, options) | client_info(client)], meta}
      _ -> {:ok, message, meta}
    end
  end
  defp server_report(_, _), do: unsupported()

  defp display(value, []), do: inspect(value)
  defp display(value, [charlists: :as_lists]), do: inspect(value, charlists: :as_lists)
  defp display(_, _), do: unsupported()

  defp server_label(%{process_label: :undefined}, _), do: []
  defp server_label(%{process_label: label}, options), do: ["\nProcess Label: ", display(label, options)]
  defp server_label(_, _), do: []

  defp registered(name) when is_atom(name), do: [registered_name: name]
  defp registered(_), do: []

  defp sender({_, {name, _}}), do: [" (from ", inspect(name), ")"]
  defp sender({from, _}), do: [" (from ", inspect(from), ")"]
  defp sender(_), do: []

  defp client_info({from, :dead}), do: ["\nClient ", inspect(from), " is dead"]
  defp client_info({_, {name, []}}), do: ["\nClient ", inspect(name), " is alive\n"]
  defp client_info({_, {_, _}}), do: unsupported()
  defp client_info({_, :remote}), do: unsupported()
  defp client_info(_), do: []


  defp started(app, node), do: {:ok, ["Application ", Atom.to_string(app), " started at " | inspect(node)]}

  # Preserve the binary tail of the iodata returned by Logger.Translator.
  defp exited(app, reason) do
    {:ok, ["Application ", Atom.to_string(app), " exited: " | application_error(reason)]}
  end
  # Application.format_error handles application names and start failures
  # before falling back to Exception.format_exit. Nested failures always
  # follow the latter rules.
  defp application_error({:already_started, app}) when is_atom(app),
    do: <<"already started application ", Atom.to_string(app)::binary>>

  defp application_error({:not_started, app}) when is_atom(app),
    do: <<"not started application ", Atom.to_string(app)::binary>>

  defp application_error({:already_loaded, app}) when is_atom(app),
    do: <<"already loaded application ", Atom.to_string(app)::binary>>

  defp application_error({:not_loaded, app}) when is_atom(app),
    do: <<"not loaded application ", Atom.to_string(app)::binary>>

  defp application_error({{:EXIT, :normal}, {module, :start, args}}),
    do: exit_text({:normal, {module, :start, args}})

  defp application_error({cause, {module, :start, args}}) when is_atom(module) and is_list(args) do
    call = Exception.format_mfa(module, :start, args)
    <<call::binary, " returned an error: ", exit_text(cause)::binary>>
  end

  defp application_error({_, {module, :start, _}} = term) when not is_atom(module),
    do: inspect(term)

  defp application_error({_, {_, :start, _}}), do: unsupported()

  defp application_error({:bad_return, {{module, :start, args}, {:EXIT, cause}}}),
    do: exit_text({cause, {module, :start, args}})

  defp application_error({:bad_return, {{module, :start, args}, value}}) when is_atom(module) and is_list(args) do
    call = Exception.format_mfa(module, :start, args)
    <<call::binary, " returned a bad value: ", inspect(value)::binary>>
  end

  defp application_error(reason), do: exit_text(reason)


  defp exit_text(reason), do: exit_text(reason, "\n    ")

  # Exception.format_exit tries a stacktrace before ordinary exit data.
  # Until the banner is available, reject both possible frame shapes.
  defp exit_text({_, [{_, _, _, _} | _]}, _indent), do: unsupported()
  defp exit_text({_, [{_, _, _} | _]}, _indent), do: unsupported()

  defp exit_text({:shutdown, {:failed_to_start_child, child, cause}}, indent) do
    failure = case cause do
      {:EXIT, nested} -> nested
      _ -> cause
    end

    nested_exit(<<"shutdown: failed to start child: ", inspect(child)::binary>>, failure, indent)
  end

  defp exit_text({cause, {module, function, args}}, indent)
       when is_atom(module) and is_atom(function) and is_list(args) and length(args) < 256 do
    call = Exception.format_mfa(module, function, args)
    nested_exit(<<"exited in: ", call::binary>>, cause, indent)
  end

  defp exit_text(reason, _indent), do: exit_reason(reason)

  defp nested_exit(message, cause, indent) do
    detail = exit_text(cause, <<indent::binary, "    ">>)
    <<message::binary, indent::binary, "** (EXIT) ", detail::binary>>
  end

  defp exit_reason(:normal), do: "normal"
  defp exit_reason(:shutdown), do: "shutdown"
  defp exit_reason(:calling_self), do: "process attempted to call itself"
  defp exit_reason(:timeout), do: "time out"
  defp exit_reason(:killed), do: "killed"
  defp exit_reason(:noconnection), do: "no connection"
  defp exit_reason(:noproc) do
    "no process: the process is not alive or there's no process currently associated with the given name, possibly because its application isn't started"
  end
  defp exit_reason({:nodedown, node}) when is_atom(node),
    do: <<"no connection to ", Atom.to_string(node)::binary>>

  defp exit_reason({:shutdown, detail}), do: <<"shutdown: ", inspect(detail)::binary>>
  defp exit_reason({:already_started, owner}), do: <<"already started: ", inspect(owner)::binary>>
  defp exit_reason({:bad_return_value, value}), do: <<"bad return value: ", inspect(value)::binary>>
  defp exit_reason({:bad_call, request}), do: <<"bad call: ", inspect(request)::binary>>
  defp exit_reason({:bad_cast, request}), do: <<"bad cast: ", inspect(request)::binary>>
  defp exit_reason(reason) when is_atom(reason), do: inspect(reason)
  defp exit_reason(_), do: unsupported()

  defp unsupported, do: :erlang.error(:unsupported_logger_translation)
end
