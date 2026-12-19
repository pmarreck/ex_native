defmodule ExNative.Std.GenServer do
  @moduledoc false

  def abcast(name, request), do: :gen_server.abcast(name, request)
  def abcast(nodes, name, request), do: :gen_server.abcast(nodes, name, request)

  # Returning a PID is independent of liveness. Resolve only local names.
  def whereis(pid) when is_pid(pid), do: pid
  def whereis(name) when is_atom(name), do: Process.whereis(name)
  def whereis({name, host}) when is_atom(name) and name != :global and is_atom(host) do
    if host == node(), do: Process.whereis(name), else: {name, host}
  end

  def format_report(%{label: {GenServer, :no_handle_info},
                      report: %{module: module, name: name, message: message}}) do
    {~c"~p ~p received unexpected message in handle_info/2: ~p~n", [module, name, message]}
  end
end

defmodule ExNative.Native.ServerDirectory do
  @moduledoc false

  def resolve(directory, key) do
    case directory.whereis_name(key) do
      :undefined -> nil
      pid when is_pid(pid) -> pid
    end
  end

  def call(directory, key, request), do: call(directory, key, request, 5000)
  def call(directory, key, request, timeout) do
    server = {:via, directory, key}
    case resolve(directory, key) do
      nil -> exit({:noproc, {GenServer, :call, [server, request, timeout]}})
      pid when is_pid(pid) ->
        try do
          GenServer.call(pid, request, timeout)
        catch
          :exit, {reason, {GenServer, :call, _}} ->
            exit({reason, {GenServer, :call, [server, request, timeout]}})
        end
    end
  end

  def erlang_call(directory, key, request) do
    erlang_call(directory, key, request, 5000, [{:via, directory, key}, request])
  end

  def erlang_call(directory, key, request, timeout) do
    erlang_call(directory, key, request, timeout, [{:via, directory, key}, request, timeout])
  end

  # Erlang catches failures during name resolution as part of gen:call.
  # Elixir resolves the name before entering its call error handler.
  defp erlang_call(directory, key, request, timeout, args) do
    case erlang_resolve(directory, key) do
      {:failed, reason} -> exit({reason, {:gen_server, :call, args}})
      pid when is_pid(pid) ->
        try do
          :gen_server.call(pid, request, timeout)
        catch
          :exit, {reason, {:gen_server, :call, _}} ->
            exit({reason, {:gen_server, :call, args}})
        end
    end
  end

  defp erlang_resolve(directory, key) do
    case directory.whereis_name(key) do
      :undefined -> {:failed, :noproc}
      pid when is_pid(pid) -> pid
    end
  catch
    :exit, reason -> {:failed, reason}
    :error, reason -> {:failed, {reason, __STACKTRACE__}}
  end

  def cast(directory, key, request) do
    try do
      directory.send(key, {:"$gen_cast", request})
    catch
      _, _ -> :ok
    end
    :ok
  end

  def stop(directory, key), do: stop(directory, key, :normal, :infinity)
  def stop(directory, key, reason), do: stop(directory, key, reason, :infinity)
  def stop(directory, key, reason, timeout) do
    server = {:via, directory, key}
    case resolve(directory, key) do
      nil -> exit({:noproc, {GenServer, :stop, [server, reason, timeout]}})
      pid when is_pid(pid) ->
        try do
          GenServer.stop(pid, reason, timeout)
        catch
          :exit, {failure, {GenServer, :stop, _}} ->
            exit({failure, {GenServer, :stop, [server, reason, timeout]}})
        end
    end
  end

  def erlang_stop(directory, key), do: erlang_stop(directory, key, :normal, :infinity)
  def erlang_stop(directory, key, reason, timeout) do
    case resolve(directory, key) do
      nil -> exit(:noproc)
      pid when is_pid(pid) -> :gen_server.stop(pid, reason, timeout)
    end
  end
end

defmodule ExNative.Native.ServerRegistration do
  @moduledoc false

  def probe(directory, key) do
    owner = directory.whereis_name(key)
    {owner === :undefined, owner}
  end

  def claim(directory, key) do
    case directory.register_name(key, self()) do
      :yes -> :yes
      :no -> :no
    end
  end

  def release(directory, key), do: directory.unregister_name(key)
end

defmodule ExNative.Std.Erlang.GenServer do
  @moduledoc false

  # Reference keys distinguish simultaneous requests with equal labels.
  def reqids_new, do: %{}

  def reqids_size(ids) when is_map(ids), do: map_size(ids)
  def reqids_size(_), do: :erlang.error(:badarg)

  def reqids_add(id, label, ids) when is_reference(id) and is_map(ids) do
    if :erlang.is_map_key(id, ids),
      do: :erlang.error(:badarg),
      else: Map.put(ids, id, label)
  end
  def reqids_add(_, _, _), do: :erlang.error(:badarg)

  def reqids_to_list(ids) when is_map(ids), do: :maps.to_list(ids)
  def reqids_to_list(_), do: :erlang.error(:badarg)

  # A standalone node has no connected peers. Explicit lists still
  # preserve repeated occurrences of this node, in the caller's order.
  def abcast(name, request) when is_atom(name), do: broadcast([node()], name, request)
  def abcast(nodes, name, request) when is_list(nodes) and is_atom(name),
    do: broadcast(nodes, name, request)

  defp broadcast([], _, _), do: :abcast
  defp broadcast([host | rest], name, request) when is_atom(host) do
    if host == node(), do: :gen_server.cast(name, request), else: :ok
    broadcast(rest, name, request)
  end
end
