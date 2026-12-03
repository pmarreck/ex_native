defmodule NativeUniqueRegistryContract do
  def main do
    registry = :native_unique_fixture
    {:ok, supervisor} =
      Registry.start_link(keys: :unique, name: registry, partitions: 2, meta: [seed: "configured"])

    metadata(registry)
    IO.inspect(Registry.count(registry) === 0)
    IO.inspect(Registry.keys(registry, self()) === [])
    IO.inspect(Registry.lookup(registry, :a) === [])
    {:ok, first_partition} = Registry.register(registry, :a, {:ready, 7})
    {:ok, second_partition} = Registry.register(registry, :b, {:ready, 8})
    IO.inspect(first_partition !== second_partition)
    IO.inspect(first_partition !== supervisor)
    IO.inspect(Registry.register(registry, :a, {:loser, 0}) === {:error, {:already_registered, self()}})
    IO.inspect(Registry.lookup(registry, :a) === [{self(), {:ready, 7}}])
    IO.inspect(Registry.lookup(registry, :b) === [{self(), {:ready, 8}}])
    IO.inspect(Registry.values(registry, :a, self()) === [{:ready, 7}])
    IO.inspect(Registry.match(registry, :a, {:ready, :_}) === [{self(), {:ready, 7}}])
    IO.inspect(Registry.match(registry, :a, {:ready, :"$1"}, [{:>, :"$1", 7}]) === [])
    IO.inspect(Registry.match(registry, :b, {:ready, :"$1"}, [{:>, :"$1", 7}]) === [{self(), {:ready, 8}}])
    IO.inspect(Registry.count_match(registry, :a, {:ready, 7}) === 1)
    IO.inspect(Registry.count_match(registry, :b, {:ready, :"$1"}, [{:is_integer, :"$1"}]) === 1)
    IO.inspect(Registry.count_match(registry, :b, {:ready, :"$1"}, [{:<, :"$1", 7}]) === 0)
    IO.inspect(Registry.update_value(registry, :missing, &promote/1) === :error)
    IO.inspect(Registry.values(registry, :a, supervisor) === [])
    IO.inspect(Registry.values(registry, :a, :not_a_pid) === [])
    IO.inspect(Registry.count(registry) === 2)
    count_selected(registry)
    select_rows(registry)
    IO.inspect(length(Registry.keys(registry, self())) === 2)
    IO.inspect(:lists.member(:a, Registry.keys(registry, self())))
    IO.inspect(:lists.member(:b, Registry.keys(registry, self())))
    IO.inspect(Registry.unregister(registry, :a))
    IO.inspect(Registry.lookup(registry, :a) === [])
    IO.inspect(Registry.unregister(registry, :a))
    IO.inspect(Registry.lookup(registry, :b) === [{self(), {:ready, 8}}])
    IO.inspect(Registry.keys(registry, self()) === [:b])
    IO.inspect(Registry.count(registry) === 1)
    IO.inspect(Registry.update_value(registry, :b, &promote/1) === {{:ready, 18}, {:ready, 8}})
    IO.inspect(Registry.lookup(registry, :b) === [{self(), {:ready, 18}}])
    dispatch(registry)
    release_registration(registry)
    contend(registry)
    reserved_keys(registry)
  end

  defp count_selected(registry) do
    IO.inspect(Registry.count_select(registry, []) === 0)
    IO.inspect(Registry.count_select(registry, [{{:_, :_, {:ready, :_}}, [], [true]}]) === 2)
    IO.inspect(
      Registry.count_select(registry, [{{:_, :_, {:ready, :"$1"}}, [{:>, :"$1", 7}], [true]}]) === 1
    )
    IO.inspect(
      Registry.count_select(registry, [
        {{:_, :_, :_}, [{:is_pid, {:element, 1, {:element, 2, :"$_"}}}], [true]}
      ]) === 2
    )
    print_invalid_projection(registry)
  end

  defp select_rows(registry) do
    IO.inspect(Registry.select(registry, []) === [])
    IO.inspect(
      Registry.select(registry, [{{:a, :_, :_}, [], [:"$_"]}]) ===
        [{:a, {self(), {:ready, 7}}}]
    )
    IO.inspect(
      Registry.select(registry, [
        {{:"$1", :"$2", :"$3"}, [{:"=:=", :"$1", :b}], [
          %{key: :"$1", owner: :"$2", value: :"$3"}
        ]}
      ]) === [%{key: :b, owner: self(), value: {:ready, 8}}]
    )
    IO.inspect(
      Enum.sort(Registry.select(registry, [{{:"$1", :_, :_}, [], [:"$1"]}])) === [:a, :b]
    )
  end

  defp print_invalid_projection(registry) do
    IO.inspect(Registry.count_select(registry, [{:_, [], [true]}]))
  rescue
    error in ArgumentError -> IO.puts(Exception.message(error))
  end

  defp release_registration(registry) do
    parent = self()
    child = spawn(fn ->
      {:ok, _} = Registry.register(registry, :child, {:ready, 9})
      send(parent, {:registered, self()})
      receive do :stop -> :ok end
    end)
    reference = Process.monitor(child)
    receive do {:registered, ^child} -> :ok end
    IO.inspect(Registry.lookup(registry, :child) === [{child, {:ready, 9}}])
    IO.inspect(Registry.keys(registry, child) === [:child])
    IO.inspect(Registry.values(registry, :child, child) === [{:ready, 9}])
    IO.inspect(Registry.update_value(registry, :child, &promote/1) === :error)
    IO.inspect(Registry.unregister_match(registry, :child, :_) === :ok)
    IO.inspect(Registry.values(registry, :child, child) === [{:ready, 9}])
    IO.inspect(Registry.count(registry) === 2)
    send(child, :stop)
    receive do {:DOWN, ^reference, :process, ^child, :normal} -> :ok end
    {:ok, _} = Registry.register(registry, :child, {:ready, 10})
    IO.inspect(Registry.lookup(registry, :child) === [{self(), {:ready, 10}}])
    IO.inspect(Registry.unregister(registry, :child))
    IO.inspect(Registry.values(registry, :child, child) === [])
  end

  defp contend(registry) do
    parent = self()
    a = spawn(fn -> contender(parent, registry) end)
    b = spawn(fn -> contender(parent, registry) end)
    first = Process.monitor(a)
    second = Process.monitor(b)
    send(a, :go)
    send(b, :go)
    won_a = receive do {:contender, ^a, won} -> won end
    won_b = receive do {:contender, ^b, won} -> won end
    IO.inspect(won_a !== won_b)
    send(a, :stop)
    send(b, :stop)
    receive do {:DOWN, ^first, :process, ^a, :normal} -> :ok end
    receive do {:DOWN, ^second, :process, ^b, :normal} -> :ok end
    {:ok, _} = Registry.register(registry, :contended, {:ready, 12})
    IO.inspect(Registry.lookup(registry, :contended) === [{self(), {:ready, 12}}])
    IO.inspect(Registry.unregister(registry, :contended))
    IO.inspect(Registry.lookup(registry, :contended) === [])
  end

  defp contender(parent, registry) do
    receive do :go -> :ok end
    won =
      case Registry.register(registry, :contended, {:ready, 11}) do
        {:ok, _} -> true
        {:error, {:already_registered, _}} -> false
      end
    send(parent, {:contender, self(), won})
    receive do :stop -> :ok end
  end

  defp reserved_keys(registry) do
    {:ok, _} = Registry.register(registry, :_, {:ready, 13})
    {:ok, _} = Registry.register(registry, :"$1", {:ready, 14})
    {:ok, _} = Registry.register(registry, "binary key", {:ready, 15})
    IO.inspect(Registry.count(registry) === 4)
    IO.inspect(:lists.member(:_, Registry.keys(registry, self())))
    IO.inspect(:lists.member(:"$1", Registry.keys(registry, self())))
    IO.inspect(:lists.member("binary key", Registry.keys(registry, self())))
    IO.inspect(Registry.unregister(registry, :_))
    IO.inspect(Registry.values(registry, :"$1", self()) === [{:ready, 14}])
    IO.inspect(Registry.match(registry, :"$1", :_) === [{self(), {:ready, 14}}])
    IO.inspect(Registry.count_match(registry, :_, :_) === 0)
    IO.inspect(Registry.count(registry) === 3)
    IO.inspect(Registry.unregister_match(registry, :"$1", {:ready, :"$1"}, [{:>, :"$1", 14}]))
    IO.inspect(Registry.count(registry) === 3)
    IO.inspect(Registry.unregister_match(registry, :"$1", {:ready, :"$1"}, [{:>=, :"$1", 14}]))
    IO.inspect(Registry.lookup(registry, :"$1") === [])
    IO.inspect(Registry.count(registry) === 2)
  end

  defp promote({:ready, value}), do: {:ready, value + 10}

  defp dispatch(registry) do
    IO.inspect(Registry.dispatch(registry, :missing, fn _ -> IO.inspect(:unexpected_dispatch) end))

    parent = self()
    reference = make_ref()

    IO.inspect(
      Registry.dispatch(registry, :b, fn entries ->
        send(parent, {reference, self(), entries})
      end, parallel: true)
    )

    receive do
      {^reference, pid, entries} ->
        IO.inspect(pid === parent)
        IO.inspect(entries === [{parent, {:ready, 18}}])
    end

    try do
      Registry.dispatch(registry, :b, fn _ -> :erlang.error(:dispatcher_failure) end)
    catch
      :error, reason -> IO.inspect(reason === :dispatcher_failure)
    end
  end

  defp metadata(registry) do
    IO.inspect(Registry.meta(registry, :seed) === {:ok, "configured"})
    IO.inspect(Registry.meta(registry, :missing) === :error)
    IO.inspect(Registry.put_meta(registry, :partitions, :public_key))
    IO.inspect(Registry.put_meta(registry, {:partition, 0}, 11))
    IO.inspect(Registry.meta(registry, :partitions) === {:ok, :public_key})
    IO.inspect(Registry.meta(registry, {:partition, 0}) === {:ok, 11})
    IO.inspect(Registry.put_meta(registry, {:partition, 0}, 12))
    IO.inspect(Registry.meta(registry, {:partition, 0}) === {:ok, 12})
    IO.inspect(Registry.delete_meta(registry, {:partition, 0}))
    IO.inspect(Registry.delete_meta(registry, {:partition, 0}))
    IO.inspect(Registry.meta(registry, {:partition, 0}) === :error)
    IO.inspect(unstarted(fn -> Registry.meta(:unstarted_registry, :key) end))
    IO.inspect(unstarted(fn -> Registry.put_meta(:unstarted_registry, :key, :value) end))
    IO.inspect(unstarted(fn -> Registry.delete_meta(:unstarted_registry, :key) end))
    IO.inspect(unstarted(fn -> Registry.start_link(keys: :unique) end))
    IO.inspect(unstarted(fn -> Registry.start_link(keys: :unique, name: 42) end))
    IO.inspect(unstarted(fn -> Registry.start_link(keys: :unique, name: :bad_parts, partitions: 0) end))
  end

  defp unstarted(function) do
    function.()
    :unexpected_success
  rescue
    error in ArgumentError -> Exception.message(error)
  end
end
