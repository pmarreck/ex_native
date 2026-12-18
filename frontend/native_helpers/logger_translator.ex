defmodule ExNative.Std.Logger.Translator do
  @moduledoc false

  # OTP names the event in label on structured Logger reports. Dedicated
  # termination formatters must run before the unknown-label skip rule.
  def translate(_, _, :report, {:logger, %{label: {:gen_server, :terminate}}}), do: unsupported()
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

  defp started(app, node), do: {:ok, ["Application ", Atom.to_string(app), " started at " | inspect(node)]}

  # Preserve the binary tail of the iodata returned by Logger.Translator.
  defp exited(app, reason) do
    {:ok, ["Application ", Atom.to_string(app), " exited: " | exit_text(reason)]}
  end

  defp exit_text(:normal), do: "normal"
  defp exit_text(:shutdown), do: "shutdown"
  defp exit_text(:calling_self), do: "process attempted to call itself"
  defp exit_text(:timeout), do: "time out"
  defp exit_text(:killed), do: "killed"
  defp exit_text(:noconnection), do: "no connection"
  defp exit_text(:noproc) do
    "no process: the process is not alive or there's no process currently associated with the given name, possibly because its application isn't started"
  end
  defp exit_text(reason) when is_atom(reason), do: inspect(reason)
  defp exit_text(_), do: unsupported()

  defp unsupported, do: :erlang.error(:unsupported_logger_translation)
end
