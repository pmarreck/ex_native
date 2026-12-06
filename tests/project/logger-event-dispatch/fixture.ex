defmodule NativeLoggerEventDispatch do
  def main do
    :ok = :logger.set_primary_config(%{level: :debug, filter_default: :log})
    :ok = :logger.set_primary_config(:metadata, %{shared: :primary, primary_only: 20})
    :ok = :logger.set_process_metadata(%{shared: :process, process_only: 21})
    :ok = :logger.add_primary_filter(:contract_primary, {&__MODULE__.primary_filter/2, :primary})
    owner = self()

    :ok = :logger.add_handler(:first, NativeLoggerDispatchRecorder,
      %{config: owner, level: :info, filters: [record: {&__MODULE__.handler_filter/2, :first}]})
    :ok = :logger.add_handler(:second, NativeLoggerDispatchRecorder,
      %{config: owner, level: :debug, filter_default: :stop,
        filters: [record: {&__MODULE__.handler_filter/2, :second}]})

    report(:all, :info, %{shared: :caller, caller_only: 22})
    report(:debug_only, :debug, %{})
    report(:first_only, :notice, %{})
    report(:silenced, :warning, %{})
    report(:remove_first, :error, %{})
    IO.inspect({:removed, :logger.get_handler_config(:first) === {:error, {:not_found, :first}}})

    :ok = :logger.remove_handler(:second)
    :ok = :logger.remove_primary_filter(:contract_primary)
    IO.puts("completed")
  end

  defp report(label, level, metadata) do
    :ok = :logger.log(level, %{label: label, changes: []}, metadata)
    drain(label)
  end

  @spec drain(atom()) :: atom()
  defp drain(label) do
    receive do
      {:recorded, ^label, id, level, changes, precedence, context, config} ->
        IO.inspect({id, label, level, changes, precedence, context, config})
        drain(label)
    after
      0 ->
        IO.inspect({:complete, label})
        :ok
    end
  end

  def primary_filter(%{msg: {:report, %{label: :silenced}}}, :primary), do: :stop

  def primary_filter(%{msg: {:report, %{label: label}}} = event, :primary) do
    %{event | msg: {:report, %{label: label, changes: [:primary]}}}
  end

  def handler_filter(%{msg: {:report, %{label: :first_only}}}, :second), do: :ignore

  def handler_filter(%{msg: {:report, %{label: label, changes: changes}}} = event, id) do
    %{event | msg: {:report, %{label: label, changes: [id | changes]}}}
  end
end

defmodule NativeLoggerDispatchRecorder do
  def log(%{level: level, msg: {:report, %{label: label, changes: changes}}, meta: meta},
          %{id: id, config: owner} = config) when is_pid(owner) do
    case {id, label} do
      {:second, :remove_first} -> :ok = :logger.remove_handler(:first)
      _ -> :ok
    end

    precedence = {Map.get(meta, :shared), Map.get(meta, :primary_only),
      Map.get(meta, :process_only), Map.get(meta, :caller_only)}
    context = {self() === owner, Map.get(meta, :pid) === owner,
      Map.get(meta, :gl) === :erlang.group_leader(), is_integer(Map.get(meta, :time))}
    config = {Map.has_key?(config, :module), Map.has_key?(config, :formatter),
      Map.has_key?(config, :level), Map.has_key?(config, :filters),
      Map.has_key?(config, :filter_default), Map.has_key?(config, :handlers)}
    send(owner, {:recorded, label, id, level, changes, precedence, context, config})
    :ok
  end
end
