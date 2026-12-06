defmodule NativePersistentTermContract do
  def main do
    IO.inspect({:initial, :persistent_term.get({:exn_persistent_term, :cache}, :missing)})
    IO.inspect({:erase_absent, :persistent_term.erase({:exn_persistent_term, :cache})})
    IO.inspect({:missing_reason, missing_reason()})
    IO.inspect({:missing_message, missing_message()})

    :ok = :persistent_term.put({:exn_persistent_term, :cache}, %{value: :cached})
    :ok = :persistent_term.put(:exn_persistent_term_key, nil)
    :ok = :persistent_term.put("exn_persistent_term_key", 42)
    IO.inspect({:distinct_keys, :persistent_term.get(:exn_persistent_term_key) === nil,
      :persistent_term.get("exn_persistent_term_key") === 42})

    :erlang.put(:exn_default_calls, 0)
    cached = :persistent_term.get({:exn_persistent_term, :cache}, default())
    IO.inspect({:hit, cached === %{value: :cached}, :erlang.get(:exn_default_calls)})
    IO.inspect({:miss, :persistent_term.get(:exn_persistent_term_missing, default()),
      :erlang.get(:exn_default_calls)})

    IO.inspect({:default_write, :persistent_term.get(:exn_persistent_term_from_default, storing_default())})

    terms = :persistent_term.get()
    IO.inspect({:snapshot, :lists.member({{:exn_persistent_term, :cache}, %{value: :cached}}, terms),
      :lists.member({:exn_persistent_term_key, nil}, terms),
      :lists.member({"exn_persistent_term_key", 42}, terms)})
    IO.inspect({:erase_stored, :persistent_term.erase({:exn_persistent_term, :cache})})
    IO.inspect({:erase_again, :persistent_term.erase({:exn_persistent_term, :cache})})
    IO.inspect({:retained, cached === %{value: :cached}})
    IO.inspect({:snapshot_removed, not :lists.member({{:exn_persistent_term, :cache}, %{value: :cached}}, :persistent_term.get())})
    IO.puts("completed")
  end

  def actors do
    parent = self()
    {writer, monitor} = spawn_monitor(fn ->
      :ok = :persistent_term.put({:exn_persistent_term, :worker}, {:first, 1})
      send(parent, :stored)
    end)

    receive do
      :stored -> :ok
    end

    receive do
      {:DOWN, ^monitor, :process, ^writer, :normal} -> :ok
    end

    first = :persistent_term.get({:exn_persistent_term, :worker})
    IO.inspect({:after_writer_exit, first === {:first, 1}})

    left = spawn(fn -> erase_on_release(parent) end)
    right = spawn(fn -> erase_on_release(parent) end)
    send(left, :release)
    send(right, :release)

    first_result = wait_erasure()
    second_result = wait_erasure()
    IO.inspect({:one_erasure, first_result !== second_result})
    IO.inspect({:after_erase, :persistent_term.get({:exn_persistent_term, :worker}, :missing)})
    IO.inspect({:retained, first === {:first, 1}})
    IO.puts("completed")
  end

  defp erase_on_release(parent) do
    receive do
      :release -> send(parent, {:erased, :persistent_term.erase({:exn_persistent_term, :worker})})
    end
  end

  defp wait_erasure do
    receive do
      {:erased, value} -> value
    end
  end

  defp default do
    :erlang.put(:exn_default_calls, Process.get(:exn_default_calls, 0) + 1)
    :fallback
  end

  defp storing_default do
    :ok = :persistent_term.put(:exn_persistent_term_from_default, :stored_during_default)
    :fallback
  end

  defp missing_reason do
    :persistent_term.get({:exn_persistent_term, :cache})
  catch
    :error, :badarg -> :badarg
  end

  defp missing_message do
    :persistent_term.get({:exn_persistent_term, :cache})
  rescue
    error in ArgumentError -> Exception.message(error)
  end
end
