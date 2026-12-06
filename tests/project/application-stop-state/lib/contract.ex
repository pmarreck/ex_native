defmodule NativeStopContract.App do

  def start(:normal, :initial) do
    owner = Application.fetch_env!(:native_stop_contract, :owner)
    {:ok, root} = Supervisor.start_link([], strategy: :one_for_one)
    true = Process.register(root, NativeStopContract.Root)
    send(owner, {:startup, self(), root})
    {:ok, root, {owner, root, :initial}}
  end

  def prep_stop({owner, root, :initial}) do
    send(owner, {:prep_stop, self(), root, Process.alive?(root)})
    {owner, root, :updated}
  end

  def stop({owner, root, marker}) do
    send(owner, {:stopped, self(), root, Process.alive?(root), marker})
    :ok
  end
end

defmodule NativeStopContract do
  def main do
    IO.inspect({:before_start, Application.stop(:native_stop_contract)})
    IO.inspect({:unknown, :application.stop(:no_such_native_app)})
    :ok = Application.put_env(:native_stop_contract, :owner, self())
    first = cycle(false)
    second = cycle(true)
    IO.inspect({:fresh_supervisor, first !== second})
    IO.inspect({:after_stop, Application.stop(:native_stop_contract)})
    IO.inspect({:resource_retained, Application.get_env(:native_stop_contract, :owner) === self()})
    IO.puts("completed")
  end

  defp cycle(raw) do
    IO.inspect({:started, Application.ensure_all_started(:native_stop_contract)})
    {starter, root} =
      receive do
        {:startup, starter, root} when is_pid(starter) -> {starter, root}
      end
    reference = Process.monitor(root)
    result =
      case raw do
        true -> :application.stop(:native_stop_contract)
        false -> Application.stop(:native_stop_contract)
      end
    IO.inspect({:stop_return, result})
    IO.inspect({:callback_exited, Process.alive?(starter) === false})
    {first, second} = receive do
      {:prep_stop, prep, ^root, alive} ->
        receive do {:stopped, stop, ^root, after_stop, marker} ->
          {{prep === starter, alive}, {stop === starter, after_stop, marker}}
        end
    end
    reason = receive do {:DOWN, ^reference, :process, ^root, reason} -> reason end
    IO.inspect({:phases, first, second, reason, Process.whereis(NativeStopContract.Root)})
    root
  end
end
