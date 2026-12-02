defmodule ExNative.JobRunner do
  @moduledoc """
  A BEAM-owned port for an ExNative integer job worker. The supervisor
  replaces the server and its port if the executable fails.
  """
  use GenServer

  def start_link({executable, observer}), do: GenServer.start_link(__MODULE__, {executable, observer})

  def run(server, input, timeout \\ 5000) when is_integer(input) do
    GenServer.call(server, {:run, input}, timeout)
  end

  @impl GenServer
  def init({executable, observer}) do
    port = Port.open({:spawn_executable, String.to_charlist(executable)}, [
      :binary, :exit_status, {:packet, 4}
    ])
    if is_pid(observer), do: send(observer, {:job_runner_ready, self()})
    {:ok, {port, %{}}}
  end

  @impl GenServer
  def handle_call({:run, input}, from, {port, pending}) do
    reference = make_ref()
    packet = :erlang.term_to_binary({:request, input, reference})
    if send_packet(port, packet) do
      {:noreply, {port, Map.put(pending, reference, from)}}
    else
      {:stop, :native_port_closed, {port, pending}}
    end
  end

  @impl GenServer
  def handle_info({port, {:data, packet}}, {port, pending}) do
    case decode(packet) do
      {:reply, result, reference} when is_integer(result) and is_reference(reference) ->
        case Map.pop(pending, reference) do
          {nil, _pending} -> {:stop, :unexpected_request_id, {port, pending}}
          {from, remaining} ->
            GenServer.reply(from, result)
            {:noreply, {port, remaining}}
        end

      _ ->
        {:stop, :invalid_native_reply, {port, pending}}
    end
  end

  def handle_info({port, {:exit_status, status}}, {port, pending}) do
    {:stop, {:native_exit, status}, {port, pending}}
  end

  defp send_packet(port, packet) do
    Port.command(port, packet)
  rescue
    ArgumentError -> false
  end

  defp decode(packet) do
    case :erlang.binary_to_term(packet, [:safe, :used]) do
      {term, used} when used == byte_size(packet) -> term
      _ -> :invalid
    end
  rescue
    ArgumentError -> :invalid
  end
end
