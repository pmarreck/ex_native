defmodule NativeActorIsolation do
  def main do
    parent = self()

    {worker, worker_ref} =
      spawn_monitor(fn ->
        receive do
          :fail -> raise "worker failed"
        end
      end)

    {linked, linked_ref} =
      spawn_monitor(fn ->
        Process.link(worker)
        send(parent, {:ready, self()})

        receive do
          :stop -> :ok
        end
      end)

    {independent, independent_ref} =
      spawn_monitor(fn ->
        receive do
          {:snapshot, saved} ->
            receive do
              :continue -> send(parent, {:saved, saved})
            end
        end
      end)

    receive do
      {:ready, ^linked} -> :ok
    after
      3_000 -> raise "missing link acknowledgement"
    end

    items = ["first", "second"]
    state = %{items: items, label: "original"}
    send(independent, {:snapshot, state})
    changed = state |> Map.put(:items, ["third" | items]) |> Map.put(:label, "updated")

    send(worker, :fail)
    observe_failure(worker, worker_ref)
    observe_failure(linked, linked_ref)
    IO.puts(Process.alive?(independent))

    send(independent, :continue)

    receive do
      {:saved, %{label: label, items: items}} ->
        IO.puts(label)
        IO.puts(Enum.join(items, ","))
        IO.puts(changed === %{items: ["third", "first", "second"], label: "updated"})
    after
      3_000 -> raise "missing immutable snapshot"
    end

    receive do
      {:DOWN, ^independent_ref, :process, ^independent, :normal} -> IO.puts("sibling finished")
    after
      3_000 -> raise "missing sibling completion"
    end

    IO.puts(send(independent, {:snapshot, state}) === {:snapshot, state})
  end

  defp observe_failure(pid, reference) do
    receive do
      {:DOWN, ^reference, :process, ^pid, {%RuntimeError{message: message}, [_ | _]}} ->
        IO.puts(message)
    after
      3_000 -> raise "missing linked failure"
    end
  end
end
