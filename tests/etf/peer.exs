defmodule EtfOracle.Worker do
  use GenServer

  def start_link(executable), do: GenServer.start_link(__MODULE__, executable)

  @impl GenServer
  def init(executable) do
    port = Port.open(
      {:spawn_executable, String.to_charlist(executable)},
      [:binary, :exit_status, {:packet, 4}]
    )

    {:ok, {port, nil}}
  end

  @impl GenServer
  def handle_call({:exchange, value, opaque}, from, {port, nil}) do
    true = Port.command(port, :erlang.term_to_binary({:request, value, opaque}))
    {:noreply, {port, from}}
  end

  @impl GenServer
  def handle_info({port, {:data, packet}}, {port, from}) do
    GenServer.reply(from, :erlang.binary_to_term(packet, [:safe]))
    {:noreply, {port, nil}}
  end

  def handle_info({port, {:exit_status, status}}, {port, _from}) do
    {:stop, {:native_exit, status}, {port, nil}}
  end

  @impl GenServer
  def terminate(_reason, {port, _}) do
    if Port.info(port), do: Port.close(port)
    :ok
  end
end

defmodule EtfOracle do
  import Bitwise
  alias EtfOracle.Worker

  def run(executable) do
    {:ok, supervisor} = Supervisor.start_link([{Worker, executable}], strategy: :one_for_one)
    [{Worker, worker, :worker, [Worker]}] = Supervisor.which_children(supervisor)
    owner = self()
    captured = 7
    function = fn value -> value + captured end
    remote = &Integer.to_string/1
    opaque = %{
      nested: [{owner, function}, %{remote: remote, binary: <<"a", 0, "b">>, bits: <<7::3>>, big: 1 <<< 96}],
      improper: [owner | function],
      extras: {:é, -0.0, make_ref()},
    }

    for value <- [0, 255, -1000, -(1 <<< 63), (1 <<< 63) - 2] do
      exchange(worker, value, opaque)
    end

    monitor = Process.monitor(worker)
    try do
      GenServer.call(worker, {:exchange, 1 <<< 80, opaque})
      raise "the signed 64-bit input should fail"
    catch
      :exit, {{:native_exit, 1}, _} -> :ok
    end

    receive do
      {:DOWN, ^monitor, :process, ^worker, {:native_exit, 1}} -> :ok
    after
      3_000 -> raise "the failing worker was not released"
    end

    replacement = replacement(supervisor, worker, 300)
    exchange(replacement, 18, opaque)
    :ok = Supervisor.stop(supervisor)
    IO.puts("Framed ETF worker, supervisor restart, and opaque fields passed")
  end

  def run_binary(executable) do
    {:ok, worker} = Worker.start_link(executable)
    owner = self()
    opaque = {owner, fn message -> send(owner, message) end}

    for value <- [<<>>, <<0, 255, 1>>, :binary.list_to_bin(Enum.to_list(0..255))] do
      {:reply, output, returned} = GenServer.call(worker, {:exchange, value, opaque})
      true = output == value <> <<0, 255>>
      true = returned === opaque
      {^owner, callback} = returned
      callback.({:opaque, value})
      receive do
        {:opaque, ^value} -> :ok
      after
        1_000 -> raise "returned closure did not work"
      end
    end

    :ok = GenServer.stop(worker)
    IO.puts("Framed ETF binary payloads and opaque fields passed")
  end

  def run_integer(executable) do
    {:ok, worker} = Worker.start_link(executable)
    owner = self()
    reference = make_ref()
    opaque = {owner, reference, &Integer.to_string/1}

    for value <- [0, -(1 <<< 63) - 1, (1 <<< 63) - 1, (1 <<< 2040) - 1, -(1 <<< 2040), 1 <<< 4096] do
      {:reply, output, returned} = GenServer.call(worker, {:exchange, value, opaque})
      true = output == value + 1
      true = returned === opaque
      {^owner, ^reference, callback} = returned
      "21" = callback.(21)
    end

    :ok = GenServer.stop(worker)
    IO.puts("Framed ETF arbitrary-precision integers and opaque fields passed")
  end

  def run_atom(executable) do
    {:ok, worker} = Worker.start_link(executable)
    owner = self()
    callback = fn value -> send(owner, {:returned, value}) end
    opaque = %{source: owner, callback: callback}

    for {request, expected} <- [{:start, :ready}, {:é, :done}, {:"", :empty}] do
      {:reply, ^expected, returned} = GenServer.call(worker, {:exchange, request, opaque})
      true = returned === opaque
      returned.callback.(expected)
      receive do
        {:returned, ^expected} -> :ok
      after
        1_000 -> raise "returned atom worker closure did not work"
      end
    end

    :ok = GenServer.stop(worker)
    IO.puts("Framed ETF atoms and opaque fields passed")
  end

  def run_term(executable) do
    {:ok, worker} = Worker.start_link(executable)
    owner = self()
    opaque = %{source: owner, callback: fn -> send(owner, :term_received) end}
    label = <<0, 255>>
    groups = %{<<1, 0>> => [-1, 0, 1 <<< 200], <<255>> => [1, 2, 3], "" => []}

    {:reply, {:empty, ^label}, ^opaque} =
      GenServer.call(worker, {:exchange, {:transform, %{}, label}, opaque})

    {:reply, {:result, result, ^label, {3, []}}, returned} =
      GenServer.call(worker, {:exchange, {:transform, groups, label}, opaque})

    true = result === %{<<1, 0>> => [0, 1, (1 <<< 200) + 1], <<255>> => [2, 3, 4], "" => []}
    true = returned === opaque
    returned.callback.()
    receive do
      :term_received -> :ok
    after
      1_000 -> raise "returned term worker closure did not work"
    end

    :ok = GenServer.stop(worker)
    IO.puts("Framed ETF tuples, lists, and maps passed")
  end

  defp exchange(worker, value, opaque) do
    {:reply, advanced, returned} = GenServer.call(worker, {:exchange, value, opaque})
    true = advanced == value + 1
    true = returned === opaque
    [{pid, closure}, %{remote: remote}] = returned.nested
    send(pid, {:opaque_result, closure.(20), remote.(14)})

    receive do
      {:opaque_result, 27, "14"} -> :ok
    after
      1_000 -> raise "returned PID or function did not work"
    end
  end

  defp replacement(_supervisor, _previous, 0), do: raise("supervisor did not restart the worker")

  defp replacement(supervisor, previous, attempts) do
    case Supervisor.which_children(supervisor) do
      [{Worker, new, :worker, [Worker]}] when is_pid(new) and new != previous -> new
      _ ->
        Process.sleep(10)
        replacement(supervisor, previous, attempts - 1)
    end
  end
end

[integer | binary] = System.argv()
EtfOracle.run(integer)
case binary do
  [] -> :ok
  [executable] -> EtfOracle.run_binary(executable)
  [executable, arbitrary] ->
    EtfOracle.run_binary(executable)
    EtfOracle.run_integer(arbitrary)
  [executable, arbitrary, atom, term] ->
    EtfOracle.run_binary(executable)
    EtfOracle.run_integer(arbitrary)
    EtfOracle.run_atom(atom)
    EtfOracle.run_term(term)
end
