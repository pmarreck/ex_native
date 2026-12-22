defmodule ExNative.Std.Logger.Translator do
  @moduledoc false

  # OTP names the event in label on structured Logger reports. Dedicated
  # termination formatters must run before the unknown-label skip rule.
  def translate(minimum, _, :report, {:logger, %{label: {:gen_server, :terminate}} = report}),
    do: server_report(minimum, report)
  def translate(_, _, :report, {:logger, %{label: {:gen_event, :terminate}}}), do: unsupported()
  def translate(_, _, :report, {:logger, %{label: {:gen_statem, :terminate}}}), do: unsupported()
  def translate(_, _, :report, {:logger, %{label: _}}), do: :skip
  def translate(_, :debug, :report, {:logger, [{:formatter_error, formatter} | data]}) do
    case Keyword.get(data, :caught) do
      {:throw, {:error, good, bad}, trace} ->
        message = <<"** (RuntimeError) bad return value from Logger formatter ",
          inspect(formatter)::binary, ", got ", inspect(bad)::binary, " after ", inspect(good)::binary>>
        case trace do
          [] -> {:ok, message}
          _ -> {:ok, <<message::binary, ?\n, Exception.format_stacktrace(trace)::binary>>}
        end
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
  def translate(level, _, :report, {{:supervisor, :progress}, data}), do: child_started(level, data)
  def translate(level, _, :report, {{:supervisor, _}, data}), do: child_failure(level, data)
  def translate(_, :error, :report, {{Task.Supervisor, :terminating},
      %{name: _, starter: _, function: _, args: _, reason: _, process_label: _}}), do: unsupported()
  def translate(level, :error, :report, {{:error_logger, :error_report}, data}), do: child_failure(level, data)
  def translate(level, :error, :report, {:supervisor_report, data}), do: child_failure(level, data)
  def translate(_, :error, :report, {:crash_report, _}), do: unsupported()
  def translate(level, :info, :report, {:progress, [{:supervisor, _} | _] = data}), do: child_started(level, data)

  def translate(level, :error, :format, {~c"** Generic server " ++ _, [name, last, state, reason | client]}) do
    options = Application.fetch_env!(:logger, :translator_inspect_opts)
    {stop, crash} = server_failure(reason)
    message = [<<"GenServer ", inspect(name)::binary, " terminating">>, stop,
      <<"\nLast message", legacy_sender(client)::binary, ": ", display(last, options)::binary>>]
    meta = [{:crash_reason, crash} | registered(name)]
    case level do
      :debug -> {:ok, [message, <<"\nState: ", display(state, options)::binary>> | legacy_client(client)], meta}
      _ -> {:ok, message, meta}
    end
  end
  def translate(_, :error, :format, {~c"Error in process " ++ _, [_, _, {_, _}]}), do: unsupported()
  def translate(_, :error, :format, {~c"Error in process " ++ _, [_, {_, _}]}), do: unsupported()

  def translate(_, _, _, _), do: :none

  # Older libraries supply positional client arguments. In debug
  # mode a dead client's text is the binary tail of the iodata.
  defp legacy_sender([]), do: ""
  defp legacy_sender([from]), do: <<" (from ", inspect(from)::binary, ")">>
  defp legacy_sender([from, frames]) when is_list(frames), do: legacy_sender([from])
  defp legacy_sender([from, node]) when is_atom(node),
    do: <<" (from ", inspect(from)::binary, " on ", inspect(node)::binary, ")">>
  defp legacy_sender(_), do: unsupported()

  defp legacy_client([from]), do: <<"\nClient ", inspect(from)::binary, " is dead">>
  defp legacy_client([from, frames]) when is_list(frames),
    do: [<<"\nClient ", inspect(from)::binary, " is alive\n">> | stack_lines(frames)]
  defp legacy_client(_), do: []

  # Structured OTP events and the older error_logger envelopes carry
  # the same ordered child fields. An id is optional for bridge children.
  defp child_started(level, [supervisor: sup, started: [{:pid, pid} | fields]]) do
    tail = ["\nPid: ", inspect(pid)]
    case fields do
      [{:id, id} | options] ->
        {:ok, ["Child ", inspect(id), " of Supervisor ", supervisor(sup), " started" |
          tail ++ child_details(level, options)]}
      _ ->
        {:ok, ["Child of Supervisor ", supervisor(sup), " started" |
          tail ++ child_details(level, fields)]}
    end
  end
  defp child_started(_, _), do: :none

  defp child_failure(level, [supervisor: sup, errorContext: context, reason: why, offender: fields]) do
    case fields do
      [{:pid, pid}, {:id, id} | rest] ->
        details = child_details(level, rest)
        extra = case context do
          :shutdown -> details
          _ when is_pid(pid) -> ["\nPid: ", inspect(pid) | details]
          _ -> details
        end
        {:ok, ["Child ", inspect(id), " of Supervisor ", supervisor(sup) |
          explanation(context, why, extra)]}
      [{:nb_children, count}, {:id, id} | rest] ->
        extra = ["\nNumber: ", Integer.to_string(count) | child_details(level, rest)]
        {:ok, ["Children ", inspect(id), " of Supervisor ", supervisor(sup) |
          explanation(context, why, extra)]}
      [{:pid, pid} | rest] ->
        extra = ["\nPid: ", inspect(pid) | child_details(level, rest)]
        {:ok, ["Child of Supervisor ", supervisor(sup) | explanation(context, why, extra)]}
      _ -> :none
    end
  end
  defp child_failure(_, _), do: :none

  defp explanation(context, reason, tail) do
    cause = case {context, reason} do
      {:start_error, {:EXIT, failure}} -> exit_text(failure)
      _ -> exit_text(reason)
    end
    [32, action(context), "\n** (exit) ", cause | tail]
  end

  defp action(:child_terminated), do: "terminated"
  defp action(:start_error), do: "failed to start"
  defp action(:shutdown_error), do: "shut down abnormally"
  defp action(:shutdown), do: "caused shutdown"

  defp supervisor({:via, _, name}), do: inspect(name)
  defp supervisor({:local, name}), do: inspect(name)
  defp supervisor({:global, name}), do: inspect(name)
  defp supervisor({owner, callback}), do: [inspect(owner), " (", inspect(callback), 41]
  defp supervisor(name), do: inspect(name)

  defp child_details(level, [{key, {m, f, args}} | rest])
       when :erlang.orelse(key === :mfargs, key === :mfa) do
    call = case args do
      :undefined -> [inspect(m), 46, Macro.inspect_atom(:remote_call, f) | "/?"]
      _ -> Exception.format_mfa(m, f, args)
    end
    ["\nStart Call: ", call | attributes(level, rest)]
  end
  defp child_details(level, [{:mod, module} | rest]),
    do: ["\nStart Module: ", inspect(module) | attributes(level, rest)]
  defp child_details(_, _), do: []

  defp attributes(:debug, [{key, value} | rest]),
    do: [attribute(key, value) | attributes(:debug, rest)]
  defp attributes(:debug, [_ | rest]), do: attributes(:debug, rest)
  defp attributes(_, _), do: []

  defp attribute(:restart_type, value), do: ["\nRestart: " | inspect(value)]
  defp attribute(:shutdown, value), do: ["\nShutdown: " | inspect(value)]
  defp attribute(:child_type, value), do: ["\nType: " | inspect(value)]
  defp attribute(:significant, value) when value not in [false, nil], do: "\nSignificant: true"
  defp attribute(_, _), do: []

  defp server_report(minimum, %{name: name, client_info: client, reason: reason,
      last_message: last, state: state} = report) do
    options = Application.fetch_env!(:logger, :translator_inspect_opts)
    {stop, crash} = server_failure(reason)
    label = server_label(report, options)
    message = ["GenServer ", inspect(name), " terminating", stop, label,
      "\nLast message", sender(client), ": ", display(last, options)]
    meta = [{:crash_reason, crash} | registered(name)]
    case minimum do
      :debug -> {:ok, [message, "\nState: ", display(state, options) | client_info(client)], meta}
      _ -> {:ok, message, meta}
    end
  end
  defp server_report(_, _), do: unsupported()

  # An empty list is ordinary exit data. Only a nonempty trace can
  # carry a reason separately from the stack in crash metadata.
  defp server_failure({cause, [frame = {_, _, _, _} | _] = trace}) do
    {banner, normalized} = traced_failure(cause, frame)
    {[banner | stack_lines(trace)], {normalized, trace}}
  end

  defp server_failure(reason), do: {stop_banner(reason), {reason, []}}

  defp failure_banner(:badarg), do: exception_banner(%ArgumentError{})
  defp failure_banner(:badarith), do: exception_banner(%ArithmeticError{})
  defp failure_banner(:system_limit), do: exception_banner(%SystemLimitError{})
  defp failure_banner(%{__exception__: true} = exception), do: exception_banner(exception)
  defp failure_banner(:cond_clause), do: exception_banner(%CondClauseError{})
  defp failure_banner(reason), do: {stop_banner(reason), reason}

  # OTP may rewrite :undef before sending the termination report.
  # Keep the rewritten reason and the original frames in crash_reason.
  defp traced_failure(:function_clause, {m, f, args, _}),
    do: exception_banner(%FunctionClauseError{module: m, function: f, arity: frame_arity(args)})
  defp traced_failure(:undef, frame), do: undefined_call(nil, frame)
  defp traced_failure(:"module could not be loaded", frame),
    do: undefined_call(:"module could not be loaded", frame)
  defp traced_failure(:"function not exported", frame),
    do: undefined_call(:"function not exported", frame)
  defp traced_failure(reason, _), do: failure_banner(reason)

  defp undefined_call(reason, {m, f, args, _}) do
    # Keep the default nil message visible to Exception.message/1.
    # A shared helper parameter widens atom fields to arbitrary atoms.
    exception = %UndefinedFunctionError{module: m, function: f,
      arity: frame_arity(args), reason: reason}
    banner(UndefinedFunctionError, Exception.message(exception), exception)
  end

  defp frame_arity(args) when is_list(args), do: length(args)
  defp frame_arity(arity) when is_integer(arity), do: arity
  defp frame_arity(_), do: unsupported()

  defp exception_banner(%{__struct__: module} = exception) do
    banner(module, Exception.message(exception), exception)
  end

  defp banner(module, message, exception) do
    text = <<"** (", inspect(module)::binary, ") ", message::binary>>
    {[?\n | text], exception}
  end

  defp stop_banner(reason), do: ["\n** (stop) " | exit_text(reason)]

  defp stack_lines(trace) do
    Enum.map(trace, fn entry -> ["\n    " | Exception.format_stacktrace_entry(entry)] end)
  end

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
  defp client_info({_, {name, [_ | _] = trace}}) do
    ["\nClient ", inspect(name), " is alive\n" | stack_lines(trace)]
  end
  defp client_info({_, {_, _}}), do: unsupported()
  defp client_info({from, :remote}) when is_pid(from),
    do: ["\nClient ", inspect(from), " is remote on node ", inspect(node(from))]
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
