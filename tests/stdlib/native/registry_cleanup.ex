defmodule NativeRegistryCleanupContract do
  @compile {:no_warn_undefined, ExNative.Native.RegistryOwner}

  def main do
    {:ok, _} = Registry.start_link(keys: :unique, name: :native_registry_shutdown)
    root = self()

    owner = spawn(fn ->
      table = :ets.new(:closing_table, [:set, :public])
      send(root, {:closing_table, table})
      receive do :stop -> :ok end
    end)

    monitor = Process.monitor(owner)
    closing = receive do {:closing_table, table} when is_reference(table) -> table end
    kept = :ets.new(:retained_table, [:set, :public])
    :ets.insert(kept, {:abandoned, {owner, 7}})
    :ets.insert(kept, {:retained, {self(), 8}})
    duplicates = :ets.new(:retained_duplicates, [:duplicate_bag, :public])
    :ets.insert(duplicates, {:abandoned, {owner, 7}})
    :ets.insert(duplicates, {:abandoned, {owner, 7}})
    :ets.insert(duplicates, {:retained, {self(), 8}})
    send(owner, :stop)
    receive do {:DOWN, ^monitor, :process, ^owner, :normal} -> :ok end
    IO.inspect(:ets.info(closing, :size) === :undefined)

    :ok =
      ExNative.Native.RegistryOwner.discard_exited_registrations(
        [
          {owner, {closing, :abandoned}},
          {owner, {kept, :abandoned}},
          {owner, {kept, :retained}},
          {owner, {duplicates, :abandoned}},
          {owner, {duplicates, :retained}}
        ],
        owner
      )

    IO.inspect(:ets.lookup(kept, :abandoned) === [])
    IO.inspect(:ets.lookup(kept, :retained) === [{:retained, {self(), 8}}])
    IO.inspect(:ets.lookup(duplicates, :abandoned) === [])
    IO.inspect(:ets.lookup(duplicates, :retained) === [{:retained, {self(), 8}}])
  end
end
