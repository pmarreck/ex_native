defmodule ExNative.Native.LoggerEvents do
  @moduledoc false

  def dispatch(level, message, caller, primary, filter_default, filters)
      when :erlang.andalso(is_map(caller), is_map(primary)) do
    process =
      case :logger.get_process_metadata() do
        metadata when is_map(metadata) -> metadata
        :undefined -> %{}
      end

    meta = Map.merge(Map.merge(source_metadata(), primary), Map.merge(process, caller))
    event = %{level: level, msg: message, meta: meta}
    case ExNative.Native.LoggerFilters.filter_event(event, filters, filter_default) do
      :stop -> :ok
      {:log, filtered} -> ExNative.Native.LoggerHandlerController.dispatch(filtered)
    end
  end

  def dispatch(_level, _message, _caller, _primary, _default, _filters),
    do: :erlang.error(:badarg)

  def callback_crashed(failure) do
    case :logger.allow(:error, :logger_server) do
      true ->
        caller = Map.merge(source_metadata(), %{
          mfa: {:logger_server, :call_h, 4},
          file: :erlang.atom_to_list(:"logger_server.erl"),
          line: 554,
          internal_log_event: true
        })
        report = [logger: :callback_crashed, process: :logger, reason: failure]
        spawn(fn ->
          %{metadata: primary, filter_default: default, filters: filters} = :logger.get_primary_config()
          dispatch(:error, {:report, report}, caller, primary, default, filters)
        end)
        :ok

      false ->
        :ok
    end
  end

  defp source_metadata do
    %{pid: self(), gl: :erlang.group_leader(), time: :erlang.system_time(:microsecond)}
  end
end
