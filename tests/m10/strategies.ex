defmodule NativeSupervisorWorker do
  def fail_to_start, do: {:error, {:invalid, :configuration}}

  def start_nested(owner) do
    Supervisor.start_link(
      [%{id: :leaf, start: {__MODULE__, :start, [owner, :leaf]}}],
      strategy: :one_for_one, max_restarts: 0
    )
  end

  def start(owner, id), do: start_with_mode(owner, id, :service)
  def start_resistant(owner, id), do: start_with_mode(owner, id, :resistant)

  defp start_with_mode(owner, id, mode) do
    supervisor = self()
    pid = spawn_link(fn ->
      Process.flag(:trap_exit, true)
      send(owner, {:started, id, self()})
      send(supervisor, {:ready, self()})
      if mode == :resistant, do: resist_shutdown(owner, id), else: work(owner, id)
    end)
    receive do {:ready, ^pid} -> {:ok, pid} end
  end

  defp resist_shutdown(owner, id) do
    receive do
      {:EXIT, _, :shutdown} ->
        send(owner, {:ignored_shutdown, id})
        receive do :stop -> :ok end
    end
  end

  defp work(owner, id) do
    receive do
      :fail -> exit(:rejected)
      :finish -> :ok
      {:finish, detail} -> exit({:shutdown, detail})
      {:query, caller, value} when is_pid(caller) and is_integer(value) ->
        send(caller, {:reply, self(), value + 1})
        work(owner, id)
      {:EXIT, _supervisor, :shutdown} -> send(owner, {:stopping, id})
    end
  end
end

defmodule NativeSupervisorOracle do
  def main do
    case System.argv() do
      ["one_for_one"] -> one_for_one()
      ["one_for_all"] -> one_for_all()
      ["rest_for_one"] -> rest_for_one()
      ["policies"] -> policies()
      ["rollback"] -> rollback()
      ["window"] -> restart_window()
      ["nested"] -> nested()
      ["service"] -> service()
      ["deadlines"] -> shutdown_deadlines()
    end
  end

  for strategy <- [:one_for_one, :one_for_all, :rest_for_one] do
    def unquote(strategy)() do
      owner = self()
      Process.flag(:trap_exit, true)

      {:ok, supervisor} =
        Supervisor.start_link(
          [
            %{id: :first, start: {NativeSupervisorWorker, :start, [owner, :first]}},
            %{id: :second, start: {NativeSupervisorWorker, :start, [owner, :second]}},
            %{id: :third, start: {NativeSupervisorWorker, :start, [owner, :third]}}
          ],
          strategy: unquote(strategy), max_restarts: 1, max_seconds: 5
        )

      {:first, _} = started()
      {:second, second} = started()
      {:third, _} = started()
      send(second, :fail)
      new_second = replacement(unquote(strategy))
      false = new_second == second

      send(new_second, :fail)
      observe_shutdown(supervisor)
    end
  end

  def policies do
    owner = self()
    Process.flag(:trap_exit, true)
    supervisor =
      case Supervisor.start_link(
        [
          %{id: :first, start: {NativeSupervisorWorker, :start, [owner, :first]}, restart: :permanent},
          %{id: :second, start: {NativeSupervisorWorker, :start, [owner, :second]}, restart: :transient},
          %{id: :third, start: {NativeSupervisorWorker, :start, [owner, :third]}, restart: :temporary}
        ],
        strategy: :one_for_one
      ) do
        {:ok, pid} when is_pid(pid) -> pid
      end

    {:first, first} = started()
    {:second, second} = started()
    {:third, third} = started()
    send(second, :fail)
    {:second, new_second} = started()
    false = new_second == second
    second_ref = Process.monitor(new_second)
    third_ref = Process.monitor(third)
    send(new_second, {:finish, :clean})
    send(third, :fail)
    receive do {:DOWN, ^second_ref, :process, ^new_second, {:shutdown, :clean}} -> :ok end
    receive do {:DOWN, ^third_ref, :process, ^third, :rejected} -> :ok end
    send(first, :finish)
    {:first, fresh} = started()
    false = fresh == first
    receive do
      {:started, _, _} -> raise "unexpected child restart"
    after
      20 -> IO.puts("non-restarting children stopped")
    end

    true = Process.exit(supervisor, :shutdown)
    stopped(:first)
    receive do {:EXIT, ^supervisor, :shutdown} -> IO.puts("parent stopped supervisor") end
  end

  def rollback do
    owner = self()
    Process.flag(:trap_exit, true)
    {:error, {:shutdown, {:failed_to_start_child, :bad, {:invalid, :configuration}}}} =
      Supervisor.start_link(
        [
          %{id: :first, start: {NativeSupervisorWorker, :start, [owner, :first]}},
          %{id: :bad, start: {NativeSupervisorWorker, :fail_to_start, []}}
        ],
        strategy: :one_for_one
      )
    {:first, _} = started()
    stopped(:first)
    receive do
      {:EXIT, _, _} -> raise "unexpected link signal on startup failure"
    after
      20 -> IO.puts("returned startup failure")
    end
  end

  def duplicate do
    Supervisor.start_link(
      [
        %{id: :duplicate, start: {NativeSupervisorWorker, :fail_to_start, []}},
        %{id: :duplicate, start: {NativeSupervisorWorker, :fail_to_start, []}}
      ],
      strategy: :one_for_one
    )
  end

  def restart_window do
    owner = self()
    Process.flag(:trap_exit, true)
    {:ok, supervisor} =
      Supervisor.start_link(
        [%{id: :first, start: {NativeSupervisorWorker, :start, [owner, :first]}}],
        strategy: :one_for_one, max_restarts: 1, max_seconds: 1
      )
    {:first, first} = started()
    send(first, :fail)
    {:first, second} = started()
    receive do after 2_100 -> :ok end
    send(second, :fail)
    {:first, third} = started()
    send(third, :fail)
    receive do {:EXIT, ^supervisor, :shutdown} -> IO.puts("expired attempt was replaced") end
  end

  def nested do
    owner = self()
    Process.flag(:trap_exit, true)
    {:ok, outer} =
      Supervisor.start_link(
        [%{id: :inner, start: {NativeSupervisorWorker, :start_nested, [owner]}, type: :supervisor}],
        strategy: :one_for_one, max_restarts: 1
      )
    {:leaf, first} = started()
    send(first, :fail)
    {:leaf, second} = started()
    false = first == second
    send(second, :fail)
    receive do {:EXIT, ^outer, :shutdown} -> IO.puts("nested shutdown escalated") end
  end

  def service do
    owner = self()
    Process.flag(:trap_exit, true)
    supervisor =
      case Supervisor.start_link(
             [
               %{id: :first, start: {NativeSupervisorWorker, :start, [owner, :first]}},
               %{id: :second, start: {NativeSupervisorWorker, :start, [owner, :second]}}
             ],
             strategy: :one_for_one
           ) do
        {:ok, pid} when is_pid(pid) -> pid
      end

    {:first, first} = started()
    {:second, second} = started()
    request(first, 41)
    monitor = Process.monitor(first)
    send(first, :fail)
    receive do {:DOWN, ^monitor, :process, ^first, :rejected} -> IO.puts("service failed") end
    {:first, fresh} = started()
    false = fresh == first
    request(second, 98)
    request(fresh, 6)
    true = Process.exit(supervisor, :shutdown)
    stopped(:second)
    stopped(:first)
    receive do {:EXIT, ^supervisor, :shutdown} -> IO.puts("service stopped") end
  end

  defp request(pid, value) do
    send(pid, {:query, self(), value})
    receive do {:reply, ^pid, returned} when is_integer(returned) -> IO.puts(returned) end
  end

  def shutdown_deadlines do
    owner = self()
    Process.flag(:trap_exit, true)
    supervisor =
      case Supervisor.start_link(
             [
               %{id: :graceful, start: {NativeSupervisorWorker, :start_resistant, [owner, :graceful]}, shutdown: 20},
               %{id: :immediate, start: {NativeSupervisorWorker, :start_resistant, [owner, :immediate]}, shutdown: :brutal_kill}
             ],
             strategy: :one_for_one
           ) do
        {:ok, pid} when is_pid(pid) -> pid
      end

    {:graceful, graceful} = started()
    {:immediate, immediate} = started()
    graceful_ref = Process.monitor(graceful)
    immediate_ref = Process.monitor(immediate)
    true = Process.exit(supervisor, :shutdown)
    receive do {:DOWN, ^immediate_ref, :process, ^immediate, :killed} -> IO.puts("immediate kill") end
    receive do {:ignored_shutdown, :graceful} -> IO.puts("shutdown delivered") end
    receive do {:DOWN, ^graceful_ref, :process, ^graceful, :killed} -> IO.puts("deadline kill") end
    receive do {:EXIT, ^supervisor, :shutdown} -> IO.puts("deadline shutdown completed") end
  end

  def empty, do: Supervisor.start_link([], strategy: :one_for_one)

  defp started do
    receive do
      {:started, label, pid} when is_atom(label) and is_pid(pid) ->
        IO.puts("started #{label}")
        {label, pid}
    after
      2_000 -> raise "missing child start"
    end
  end

  defp replacement(:one_for_one) do
    {:second, pid} = started()
    pid
  end

  defp replacement(:one_for_all) do
    stopped(:third)
    stopped(:first)
    {:first, _} = started()
    {:second, pid} = started()
    {:third, _} = started()
    pid
  end

  defp replacement(:rest_for_one) do
    stopped(:third)
    {:second, pid} = started()
    {:third, _} = started()
    pid
  end

  defp stopped(id) do
    receive do
      {:stopping, ^id} -> IO.puts("stopping #{id}")
    after
      2_000 -> raise "missing child shutdown"
    end
  end

  defp observe_shutdown(supervisor) do
    stopped(:third)
    stopped(:first)
    receive do
      {:EXIT, ^supervisor, :shutdown} -> IO.puts("restart intensity reached")
    after
      2_000 -> raise "supervisor did not stop"
    end
  end
end
