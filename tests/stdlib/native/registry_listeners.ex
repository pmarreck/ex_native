defmodule NativeRegistryListenersContract do
  def main do
    listener = :native_registry_listener
    true = Process.register(self(), listener)
    unique = :native_listener_unique
    {:ok, _} =
      Registry.start_link(keys: :unique, name: unique, meta: [marker: :ok],
        listeners: [:native_registry_listener])
    IO.inspect(Registry.meta(unique, :marker) === {:ok, :ok})
    owner = self()
    {:ok, _} = Registry.register(unique, :work, 1)
    IO.inspect(register_event(unique, owner, 1))
    {:error, {:already_registered, ^owner}} = Registry.register(unique, :work, 2)
    IO.inspect(no_event())
    :ok = Registry.unregister(unique, :work)
    IO.inspect(unregister_event(unique, owner))
    :ok = Registry.unregister(unique, :work)
    IO.inspect(unregister_event(unique, owner))

    duplicate = :native_listener_duplicate
    {:ok, _} = Registry.start_link(keys: :duplicate, name: duplicate, listeners: [:native_registry_listener])
    {:ok, _} = Registry.register(duplicate, :work, 1)
    {:ok, _} = Registry.register(duplicate, :work, 2)
    IO.inspect(register_event(duplicate, owner, 1))
    IO.inspect(register_event(duplicate, owner, 2))
    :ok = Registry.unregister_match(duplicate, :work, 1)
    IO.inspect(no_event())
    :ok = Registry.unregister_match(duplicate, :work, 2)
    IO.inspect(unregister_event(duplicate, owner))

    multiple = :native_listener_multiple
    {:ok, _} =
      Registry.start_link(keys: :unique, name: multiple,
        listeners: [:native_registry_listener, :native_registry_listener])
    {:ok, _} = Registry.register(multiple, :work, 3)
    IO.inspect(register_event(multiple, owner, 3))
    IO.inspect(register_event(multiple, owner, 3))
    :ok = Registry.unregister(multiple, :work)
    IO.inspect(unregister_event(multiple, owner))
    IO.inspect(unregister_event(multiple, owner))
    IO.inspect(no_event())
    true = Process.unregister(listener)
  end

  defp register_event(registry, owner, value) do
    receive do
      {:register, ^registry, :work, ^owner, ^value} -> true
    end
  end

  defp unregister_event(registry, owner) do
    receive do
      {:unregister, ^registry, :work, ^owner} -> true
    end
  end

  defp no_event do
    receive do
      {:register, _, _, _, _} -> false
      {:unregister, _, _, _} -> false
    after
      0 -> true
    end
  end
end
