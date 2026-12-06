defmodule NativeNamedSupervisor do
  def main do
    Process.flag(:trap_exit, true)
    IO.inspect(Supervisor.start_link([], strategy: :one_for_one, name: :undefined))
    {:ok, unnamed} = Supervisor.start_link([], strategy: :one_for_one, name: nil)
    IO.inspect(Process.info(unnamed, :registered_name))

    IO.inspect(Supervisor.start_link(
      [%{id: :refusal, start: {NativeNamedSupervisor, :refuse, []}}],
      strategy: :one_for_one,
      name: :native_named_supervisor
    ))
    IO.inspect(Process.whereis(:native_named_supervisor))

    {:ok, root} = start(:native_named_supervisor)
    receive do
      {:child_started, supervisor} -> IO.inspect({:name_before_child, supervisor === root})
    end

    {:error, {:already_started, owner}} = start(:native_named_supervisor)
    IO.inspect({:collision, owner === root})
    reference = Process.monitor(root)
    true = Process.exit(root, :shutdown)
    receive do
      {:DOWN, ^reference, :process, ^root, reason} -> IO.inspect(reason)
    end

    IO.inspect(Process.whereis(:native_named_supervisor))
    {:ok, replacement} = start(:native_named_supervisor)
    receive do
      {:child_started, supervisor} -> IO.inspect({:name_reused, supervisor === replacement})
    end
    IO.puts("completed")
  end

  defp start(name) do
    Supervisor.start_link(
      [%{id: :worker, start: {NativeNamedSupervisor, :child, [self()]}}],
      strategy: :one_for_one,
      name: name
    )
  end

  def refuse, do: {:error, :refused}

  def child(owner) do
    send(owner, {:child_started, Process.whereis(:native_named_supervisor)})
    {:ok, spawn_link(fn -> receive do :finish -> :ok end end)}
  end
end
