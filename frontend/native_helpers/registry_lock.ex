Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Native.RegistryLockServer do
  @moduledoc false
  import Kernel, except: [and: 2, or: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2, or: 2]

  def init(partition) do
    Process.flag(:trap_exit, true)
    {:ok, {partition, %{}}}
  end

  def handle_call({:lock, key}, from, {partition, locks}) do
    lock =
      case Map.fetch(locks, key) do
        {:ok, {monitor, queue}} ->
          {monitor, :queue.in(from, queue)}

        :error ->
          {grant(key, from), :queue.new()}
      end

    {:noreply, {partition, Map.put(locks, key, lock)}}
  end

  def handle_info({:release_lock, key, monitor}, state)
      when (is_atom(key) or is_binary(key)) and is_reference(monitor),
    do: release(key, monitor, state)

  def handle_info({{:registry_lock_owner, key}, monitor, :process, _, _}, state)
      when (is_atom(key) or is_binary(key)) and is_reference(monitor),
    do: release(key, monitor, state)

  def handle_info({:EXIT, pid, _}, {partition, _} = state) when pid === partition,
    do: {:stop, :normal, state}
  def handle_info(_, state), do: {:noreply, state}

  defp release(key, monitor, {partition, locks}) do
    locks =
      case Map.fetch(locks, key) do
        {:ok, {^monitor, queue}} ->
          Process.demonitor(monitor, [:flush])

          case next(key, queue) do
            :empty -> Map.delete(locks, key)
            {next_monitor, rest} -> Map.put(locks, key, {next_monitor, rest})
          end

        _ ->
          locks
      end

    {:noreply, {partition, locks}}
  end

  defp next(key, queue) do
    case :queue.out(queue) do
      {:empty, _} ->
        :empty

      {{:value, {pid, _} = from}, rest} ->
        case Process.alive?(pid) do
          true -> {grant(key, from), rest}
          false -> next(key, rest)
        end
    end
  end

  defp grant(key, {pid, _} = from) do
    monitor = Process.monitor(pid, tag: {:registry_lock_owner, key})
    GenServer.reply(from, monitor)
    monitor
  end
end
