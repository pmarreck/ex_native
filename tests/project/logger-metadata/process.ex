defmodule NativeLoggerProcessMetadata do
  def main do
    IO.inspect({:initial, :logger.get_process_metadata() === :undefined, Logger.metadata() === []})
    :ok = :logger.set_process_metadata(%{label: :first, token: :held})
    IO.inspect({:dictionary, :erlang.get(:"$logger_metadata$") === %{label: :first, token: :held}})
    :ok = :logger.update_process_metadata(%{label: :second, extra: :new})
    IO.inspect({:merged, :logger.get_process_metadata() === %{label: :second, extra: :new, token: :held}})

    :ok = Logger.metadata(label: :third, token: nil)
    IO.inspect({:updated, Enum.sort(Logger.metadata()) === [extra: :new, label: :third]})
    :ok = :logger.update_process_metadata(%{label: nil})
    IO.inspect({:raw_nil, :logger.get_process_metadata() === %{label: nil, extra: :new}})

    :ok = Logger.reset_metadata(label: :reset, extra: nil)
    IO.inspect({:reset, Logger.metadata() === [label: :reset]})
    :ok = Logger.reset_metadata()
    IO.inspect({:empty, :logger.get_process_metadata() === %{}})
    :ok = :logger.unset_process_metadata()
    IO.inspect({:removed, :logger.get_process_metadata() === :undefined})

    :ok = Logger.metadata(%{label: :from_map, extra: nil})
    IO.inspect({:from_absent, Logger.metadata() === [label: :from_map]})
    IO.inspect({:invalid, invalid_set([]), invalid_update(:invalid)})
    IO.inspect({:unchanged, Logger.metadata() === [label: :from_map]})
    :ok = :logger.unset_process_metadata()
    :ok = Logger.metadata(a: 1, a: nil)
    IO.inspect({:first, Logger.metadata()})
    :ok = Logger.metadata(a: 1, a: nil)
    IO.inspect({:updated_twice, Logger.metadata()})
    :ok = Logger.reset_metadata(a: 2, a: nil)
    IO.inspect({:reset_twice, Logger.metadata()})
    IO.puts("completed")
  end

  def actors do
    :ok = :logger.set_process_metadata(%{label: :parent})
    parent = self()

    worker =
      spawn(fn ->
        before = :logger.get_process_metadata() === :undefined
        :ok = :logger.update_process_metadata(%{label: :child})
        after_update = :logger.get_process_metadata() === %{label: :child}
        :ok = :logger.unset_process_metadata()
        send(parent, {:worker_metadata, before, after_update, :logger.get_process_metadata() === :undefined})

        receive do
          :finish -> :ok
        end
      end)

    monitor = Process.monitor(worker)

    receive do
      {:worker_metadata, before, after_update, after_unset} ->
        IO.inspect({:child, before, after_update, after_unset})
    end

    send(worker, :finish)

    receive do
      {:DOWN, ^monitor, :process, ^worker, :normal} -> :ok
    end

    IO.inspect({:parent, :logger.get_process_metadata() === %{label: :parent}})
    IO.puts("completed")
  end

  defp invalid_set(value) do
    :logger.set_process_metadata(value)
  catch
    :error, :badarg -> :badarg
  end

  defp invalid_update(value) do
    :logger.update_process_metadata(value)
  rescue
    error in ArgumentError -> Exception.message(error)
  end
end
