Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Native.Registry do
  import Kernel, except: [and: 2, or: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2, or: 2]
  @moduledoc false

  def start_link(options) do
    case :lists.keyfind(:name, 1, options) do
      {:name, name} ->
        start_named(name, Keyword.get(options, :partitions, 1), initial_metadata(options),
          duplicate_option?(options), initial_listeners(options))

      false -> :erlang.error(ArgumentError.exception("expected :name option to be present"))
    end
  end

  defp duplicate_option?(options) do
    case :lists.keyfind(:keys, 1, options) do
      {:keys, :duplicate} -> true
      {:keys, {:duplicate, :pid}} -> true
      _ -> false
    end
  end

  defp initial_metadata(options) do
    case :lists.keyfind(:meta, 1, options) do
      {:meta, entries} when is_list(entries) -> entries
      _ -> []
    end
  end

  defp initial_listeners(options) do
    case :lists.keyfind(:listeners, 1, options) do
      {:listeners, entries} when is_list(entries) ->
        Enum.map(entries, fn listener when is_atom(listener) -> listener end)
      _ -> []
    end
  end

  defp start_named(name, partitions, entries, duplicate, listeners)
       when is_atom(name) and is_integer(partitions) and partitions > 0 do
    GenServer.start_link(ExNative.Native.RegistryOwner, {name, partitions, entries, duplicate, listeners}, name: name)
  end

  defp start_named(name, _, _, _, _) when not is_atom(name) do
    :erlang.error(ArgumentError.exception(:erlang.iolist_to_binary(["expected :name to be an atom, got: ", inspect(name)])))
  end

  defp start_named(_, partitions, _, _, _) do
    :erlang.error(ArgumentError.exception(:erlang.iolist_to_binary([
      "expected :partitions to be a positive integer, got: ", inspect(partitions)
    ])))
  end

  def register(registry, key, value) when is_atom(registry) do
    partitions = partition_count(registry)
    owner = self()
    {partition, owner_table, registrations} = route(registry, :erlang.phash2(owner, partitions))

    result =
      case duplicate?(registry) do
        true ->
          Process.link(partition)
          :ets.insert(registrations, {owner, {owner_table, key}})
          :ets.insert(owner_table, {key, {owner, value}})
          {:ok, partition}

        false ->
          {_, table, _} = route(registry, :erlang.phash2(key, partitions))
          register_unique(partition, registrations, table, key, value, owner)
      end

    case result do
      {:ok, _} ->
        notify_listeners(registry, {:register, registry, key, owner, value})
      _ -> :ok
    end
    result
  end

  defp register_unique(partition, registrations, table, key, value, owner) do
    Process.link(partition)
    :ets.insert(registrations, {owner, {table, key}})
    case :ets.insert_new(table, {key, {owner, value}}) do
      true ->
        {:ok, partition}

      false ->
        existing_registration(partition, registrations, table, key, value, owner)
    end
  end

  defp existing_registration(partition, registrations, table, key, value, owner) do
    case :ets.lookup(table, key) do
      [{_, {registered, _}} = record] when is_pid(registered) ->
        case Process.alive?(registered) do
          true ->
            case owner === registered do
              true -> :ok
              false -> release_registration(partition, registrations, table, key, owner)
            end

            {:error, {:already_registered, registered}}

          false ->
            :ets.delete_object(table, record)
            register_unique(partition, registrations, table, key, value, owner)
        end

      [] ->
        register_unique(partition, registrations, table, key, value, owner)
    end
  end

  def lookup(registry, key) when is_atom(registry) do
    for table <- key_tables(registry, key), is_reference(table),
        entry <- lookup_table(table, key), do: entry
  end

  defp lookup_table(table, key) do
    for {_, {owner, value}} <- :ets.lookup(table, key), is_pid(owner), do: {owner, value}
  end

  def unregister(registry, key) when is_atom(registry) do
    unregister_match(registry, key, :_, [])
  end

  defp release_registration(partition, registrations, table, key, owner) do
    :ets.delete_object(registrations, {owner, {table, key}})

    case :ets.member(registrations, owner) do
      false -> Process.unlink(partition)
      true -> :ok
    end
  end

  def keys(registry, owner) when is_atom(registry) and is_pid(owner) do
    partitions = partition_count(registry)
    {_, _, registrations} = route(registry, :erlang.phash2(owner, partitions))

    for {^owner, {table, key}} <- :ets.lookup(registrations, owner), is_reference(table),
        _ <- owned_rows(table, key, owner), do: key
  end

  defp owned_rows(table, key, owner) do
    for {_, {^owner, value}} <- :ets.lookup(table, key), do: value
  rescue
    ArgumentError -> []
  end

  def values(registry, key, owner) when is_atom(registry) do
    partitions = partition_count(registry)
    case duplicate?(registry) do
      true ->
        {_, table, _} = route(registry, :erlang.phash2(owner, partitions))
        owned_rows(table, key, owner)

      false ->
        {_, table, _} = route(registry, :erlang.phash2(key, partitions))
        owned_rows(table, key, owner)
    end
  end

  def dispatch(registry, key, function), do: dispatch(registry, key, function, [])

  def dispatch(registry, key, function, options)
      when is_atom(registry) and is_function(function, 1) do
    partitions = partition_count(registry)
    case duplicate?(registry) do
      true ->
        case Keyword.get(options, :parallel, false) do
          true when partitions > 1 ->
            :erlang.error(ArgumentError.exception("native parallel Registry dispatch is unsupported"))
          _ ->
            dispatch_partitions(registry, key, function, partitions)
        end

      false ->
        {_, table, _} = route(registry, :erlang.phash2(key, partitions))
        dispatch_table(table, key, function)
    end
    :ok
  end

  defp dispatch_partitions(_, _, _, 0), do: :ok
  defp dispatch_partitions(registry, key, function, remaining) when is_integer(remaining) do
    index = remaining - 1
    {_, table, _} = route(registry, index)
    dispatch_table(table, key, function)
    dispatch_partitions(registry, key, function, index)
  end

  defp dispatch_table(table, key, function) do
    case lookup_table(table, key) do
      [] -> :ok
      entries -> function.(entries)
    end
    :ok
  end

  def lock(registry, key, function) when is_atom(registry) and is_function(function, 0) do
    partitions = partition_count(registry)
    {partition, _, _} = route(registry, :erlang.phash2(key, partitions))
    server = lock_server(partition)
    request = GenServer.call(server, {:lock, key}, :infinity)

    try do
      function.()
    after
      send(server, {:release_lock, key, request})
    end
  end

  defp lock_server(partition) do
    request = Process.monitor(partition)
    send(partition, {:registry_lock_server, self(), request})

    receive do
      {:registry_lock_ready, ^request, server} when is_pid(server) ->
        Process.demonitor(request, [:flush])
        server

      {:DOWN, ^request, :process, ^partition, reason} ->
        :erlang.exit(reason)
    end
  end

  def match(registry, key, pattern), do: match(registry, key, pattern, [])

  def match(registry, key, pattern, guards)
      when is_atom(registry) and is_list(guards) do
    key_guard = {:"=:=", {:element, 1, :"$_"}, {:const, key}}
    for table <- key_tables(registry, key), is_reference(table),
        pair <- :ets.select(table,
          [{{:_, {:_, pattern}}, [key_guard | guards], [{:element, 2, :"$_"}]}]),
        do: pair
  end

  def count_match(registry, key, pattern), do: count_match(registry, key, pattern, [])

  def count_match(registry, key, pattern, guards)
      when is_atom(registry) and is_list(guards) do
    partitions = partition_count(registry)
    key_guard = {:"=:=", {:element, 1, :"$_"}, {:const, key}}
    specification = [{{:_, {:_, pattern}}, [key_guard | guards], [true]}]
    case duplicate?(registry) do
      true ->
        count_selected(registry, partitions, 0, specification, 0)
      false ->
        {_, table, _} = route(registry, :erlang.phash2(key, partitions))
        :ets.select_count(table, specification)
    end
  end

  def unregister_match(registry, key, pattern), do: unregister_match(registry, key, pattern, [])

  def unregister_match(registry, key, pattern, guards)
      when is_atom(registry) and is_list(guards) do
    partitions = partition_count(registry)
    owner = self()
    owner_index = :erlang.phash2(owner, partitions)
    {partition, owner_table, registrations} = route(registry, owner_index)
    table =
      case duplicate?(registry) do
        true -> owner_table
        false ->
          {_, table, _} = route(registry, :erlang.phash2(key, partitions))
          table
      end
    key_guard = {:"=:=", {:element, 1, :"$_"}, {:const, key}}

    :ets.select_delete(table, [{{:_, {owner, pattern}}, [key_guard | guards], [true]}])
    case owned_rows(table, key, owner) do
      [] ->
        release_registration(partition, registrations, table, key, owner)
        notify_listeners(registry, {:unregister, registry, key, owner})
      _ -> :ok
    end
    :ok
  end

  def update_value(registry, key, update) when is_atom(registry) and is_function(update, 1) do
    partitions = partition_count(registry)
    case duplicate?(registry) do
      true ->
        :erlang.error(ArgumentError.exception(
          "Registry.update_value/3 is not supported for {:duplicate, :pid} registries"))
      false ->
        {_, table, _} = route(registry, :erlang.phash2(key, partitions))
        update_unique(table, key, update)
    end
  end

  defp update_unique(table, key, update) do
    owner = self()
    case :ets.lookup(table, key) do
      [{_, {^owner, previous}}] ->
        next = update.(previous)
        :ets.insert(table, {key, {owner, next}})
        {next, previous}

      _ ->
        :error
    end
  end

  def count(registry) when is_atom(registry) do
    count_partitions(registry, partition_count(registry), 0, 0)
  end

  def count_select(registry, specification)
      when is_atom(registry) and is_list(specification) do
    partitions = partition_count(registry)
    grouped =
      for clause <- specification do
        case clause do
          {{key, owner, value}, guards, body} ->
            {{key, {owner, value}}, guards, body}

          _ ->
            description = :erlang.iolist_to_binary([
              "invalid match specification in Registry.count_select/2: ", inspect(specification)
            ])
            :erlang.error(ArgumentError.exception(description))
        end
      end

    count_selected(registry, partitions, 0, grouped, 0)
  end

  def projection_tables(registry) when is_atom(registry) do
    collect_projection_tables(registry, partition_count(registry), 0)
  end

  defp key_tables(registry, key) do
    partitions = partition_count(registry)
    case duplicate?(registry) do
      true -> collect_projection_tables(registry, partitions, 0)
      false ->
        {_, table, _} = route(registry, :erlang.phash2(key, partitions))
        [table]
    end
  end

  defp collect_projection_tables(_, partitions, index) when index >= partitions, do: []

  defp collect_projection_tables(registry, partitions, index) do
    case route(registry, index) do
      {_, table, _} when is_reference(table) ->
        [table | collect_projection_tables(registry, partitions, index + 1)]
    end
  end

  defp count_selected(_, partitions, index, _, total) when index >= partitions, do: total

  defp count_selected(registry, partitions, index, specification, total) do
    {_, table, _} = route(registry, index)
    selected = :ets.select_count(table, specification)
    count_selected(registry, partitions, index + 1, specification, total + selected)
  end

  defp count_partitions(_, count, index, total) when index >= count, do: total

  defp count_partitions(registry, count, index, total) do
    {_, table, _} = route(registry, index)

    size =
      case :ets.info(table, :size) do
        size when is_integer(size) -> size
        :undefined -> 0
      end

    count_partitions(registry, count, index + 1, total + size)
  end

  def meta(registry, key) when is_atom(registry) and (is_atom(key) or is_tuple(key)) do
    case :ets.lookup(registry, key) do
      [{^key, value}] -> {:ok, value}
      _ -> :error
    end
  rescue
    ArgumentError ->
      :erlang.error(ArgumentError.exception(:erlang.iolist_to_binary([
        "unknown registry: ", inspect(registry),
        ". Either the registry name is invalid or the registry is not running, ",
        "possibly because its application isn't started"
      ])))
  end

  def put_meta(registry, key, value) when is_atom(registry) and (is_atom(key) or is_tuple(key)) do
    :ets.insert(registry, {key, value})
    :ok
  rescue
    ArgumentError -> unknown_registry(registry)
  end

  def delete_meta(registry, key) when is_atom(registry) and (is_atom(key) or is_tuple(key)) do
    :ets.delete(registry, key)
    :ok
  rescue
    ArgumentError -> unknown_registry(registry)
  end

  defp partition_count(registry) do
    case :ets.lookup(registry, -1) do
      [{-1, partitions}] when is_integer(partitions) -> partitions
    end
  rescue
    ArgumentError -> unknown_registry(registry)
  end

  defp duplicate?(registry) do
    case :ets.lookup(registry, -2) do
      [{-2, true}] -> true
      _ -> false
    end
  end

  defp notify_listeners(registry, message), do: notify_listeners(registry, message, -3)

  defp notify_listeners(registry, message, slot) do
    case :ets.lookup(registry, slot) do
      [{^slot, listener}] when is_atom(listener) ->
        send(listener, message)
        notify_listeners(registry, message, slot - 1)
      _ -> :ok
    end
  end

  defp unknown_registry(registry) do
    :erlang.error(ArgumentError.exception(:erlang.iolist_to_binary(["unknown registry: ", inspect(registry)])))
  end

  defp route(registry, partition) do
    case :ets.lookup(registry, partition) do
      [{^partition, {pid, table, registrations}}]
      when is_pid(pid) and is_reference(table) and is_reference(registrations) ->
        {pid, table, registrations}
    end
  end
end

defmodule ExNative.Native.RegistryOwner do
  @moduledoc false
  import Kernel, except: [and: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2]

  def init({name, partitions, entries, duplicate, listeners}) do
    directory = :ets.new(name, [:named_table, :set, :public])
    :ets.insert(directory, {-1, partitions})
    :ets.insert(directory, {-2, duplicate})
    store_listeners(directory, listeners, -3)
    store_metadata(directory, entries)
    start_partitions(directory, partitions, 0, duplicate)
    {:ok, directory}
  end

  # Negative directory keys are reserved for the internal registry settings.
  defp store_listeners(_, [], _), do: :ok
  defp store_listeners(directory, [listener | rest], slot) when is_atom(listener) do
    :ets.insert(directory, {slot, listener})
    store_listeners(directory, rest, slot - 1)
  end

  defp store_metadata(_, []), do: :ok
  defp store_metadata(directory, [{key, value} | rest]) do
    :ets.insert(directory, {key, value})
    store_metadata(directory, rest)
  end

  defp start_partitions(_, count, index, _) when index >= count, do: :ok

  defp start_partitions(directory, count, index, duplicate) do
    owner = self()
    partition = spawn_link(fn -> partition(owner, duplicate) end)
    receive do
      {:registry_partition_ready, ^partition, table, registrations}
      when is_reference(table) and is_reference(registrations) ->
        :ets.insert(directory, {index, {partition, table, registrations}})
    end
    start_partitions(directory, count, index + 1, duplicate)
  end

  defp partition(owner, duplicate) do
    Process.flag(:trap_exit, true)
    table =
      case duplicate do
        true -> :ets.new(:native_registry_partition, [:duplicate_bag, :public])
        false -> :ets.new(:native_registry_partition, [:set, :public])
      end
    registrations = :ets.new(:native_registry_owners, [:bag, :public])
    send(owner, {:registry_partition_ready, self(), table, registrations})
    partition_loop(owner, registrations, nil)
  end

  defp partition_loop(owner, registrations, lock_server) do
    receive do
      {:EXIT, ^owner, _} ->
        :ok

      {:EXIT, ^lock_server, _} when is_pid(lock_server) ->
        partition_loop(owner, registrations, nil)

      {:EXIT, registered, _} ->
        discard_exited_registrations(:ets.take(registrations, registered), registered)
        partition_loop(owner, registrations, lock_server)

      {:registry_lock_server, requestor, request}
      when is_pid(requestor) and is_reference(request) ->
        server = ensure_lock_server(lock_server)
        send(requestor, {:registry_lock_ready, request, server})
        partition_loop(owner, registrations, server)
    end
  end

  defp ensure_lock_server(server) when is_pid(server), do: server

  defp ensure_lock_server(nil) do
    {:ok, server} = GenServer.start_link(ExNative.Native.RegistryLockServer, self(), [])
    server
  end

  def discard_exited_registrations([], _), do: :ok

  def discard_exited_registrations([{_, {table, key}} | rest], registered) when is_reference(table) do
    delete_exited_row(table, key, registered)
    discard_exited_registrations(rest, registered)
  end

  defp delete_exited_row(table, key, registered) do
    key_guard = {:"=:=", {:element, 1, :"$_"}, {:const, key}}
    :ets.select_delete(table, [{{:_, {registered, :_}}, [key_guard], [true]}])
    :ok
  rescue
    # A partition may have already closed this table during registry shutdown.
    ArgumentError -> :ok
  end
end
