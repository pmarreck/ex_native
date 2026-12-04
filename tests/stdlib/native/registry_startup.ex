defmodule NativeRegistryStartupContract do
  def main do
    options = [keys: :unique, name: :native_registry_startup, meta: [counter: 12], compressed: true]
    spec = Registry.child_spec(options)
    IO.inspect({spec.id, spec.start, spec.type})
    fallback = Registry.child_spec([])
    IO.inspect({fallback.id, fallback.start, fallback.type})
    {:ok, pid} = Registry.start_link(options)
    IO.inspect({is_pid(pid), Registry.meta(:native_registry_startup, :counter)})
  end

  def invalid do
    IO.inspect(start([name: :missing_keys]))
    IO.inspect(start([keys: {:duplicate, :neither}]))
    IO.inspect(start([keys: :unique]))
    IO.inspect(start([keys: :unique, name: 99]))
    IO.inspect(start([keys: :unique, name: :invalid_metadata, meta: [:bare]]))
    IO.inspect(start([keys: :unique, name: :invalid_meta_type, meta: 5, partitions: 0]))
    IO.inspect(start([keys: :unique, name: :invalid_partitions, partitions: 0, listeners: 7]))
    IO.inspect(start([keys: :unique, name: :invalid_listeners, listeners: [:valid, 3]]))
    IO.inspect(start([keys: :unique, name: :invalid_listener_type, listeners: :named]))
    IO.inspect(start([keys: :unique, name: :invalid_compression, compressed: :yes]))
  end

  defp start(options) do
    case Registry.start_link(options) do
      {:ok, _pid} -> :unexpected_success
      {:error, reason} -> {:unexpected_error, reason}
    end
  rescue
    error in ArgumentError -> {:raised, Exception.message(error)}
  end
end
