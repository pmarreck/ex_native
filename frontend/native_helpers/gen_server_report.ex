defmodule ExNative.Std.GenServer do
  @moduledoc false

  def abcast(name, request), do: :gen_server.abcast(name, request)
  def abcast(nodes, name, request), do: :gen_server.abcast(nodes, name, request)

  # Returning a PID is independent of liveness. Resolve only local names.
  def whereis(pid) when is_pid(pid), do: pid
  def whereis(name) when is_atom(name), do: Process.whereis(name)
  def whereis({:global, key}),
    do: ExNative.Native.ServerDirectory.resolve(ExNative.Native.GlobalDirectory, key)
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
  # Keep the public address intact for exits and synthetic DOWN messages.
  defp address(ExNative.Native.GlobalDirectory, key), do: {:global, key}
  defp address(directory, key), do: {:via, directory, key}

  def send_request(directory, key, request) do
    case directory.whereis_name(key) do
      :undefined -> failed_request(address(directory, key), :noproc)
      pid when is_pid(pid) -> :gen_server.send_request(pid, request)
    end
  catch
    :exit, reason -> failed_request(address(directory, key), reason)
  end

  def send_request(directory, key, request, label, ids) when is_map(ids),
    do: Map.put(ids, send_request(directory, key, request), label)

  def failed_request(server, reason) do
    ref = make_ref()
    send(self(), {:DOWN, ref, :process, server, reason})
    ref
  end


  def resolve(directory, key) do
    case directory.whereis_name(key) do
      :undefined -> nil
      pid when is_pid(pid) -> pid
    end
  end

  def call(directory, key, request), do: call(directory, key, request, 5000)
  def call(directory, key, request, timeout) do
    server = address(directory, key)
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
    erlang_call(directory, key, request, 5000, [address(directory, key), request])
  end

  def erlang_call(directory, key, request, timeout) do
    erlang_call(directory, key, request, timeout, [address(directory, key), request, timeout])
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
    server = address(directory, key)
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
  # The first frame carries arguments. The remaining frames are the
  # calling sites in the pinned gen_server and proc_lib sources.
  def missing_init(module, arg) do
    {:stop, {:undef, [
      {module, :init, [arg], []},
      {:gen_server, :init_it, 2, [file: ~c"gen_server.erl", line: 2276]},
      {:gen_server, :init_it, 6, [file: ~c"gen_server.erl", line: 2236]},
      {:proc_lib, :init_p_do_apply, 3, [file: ~c"proc_lib.erl", line: 333]}
    ]}}
  end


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

  def send_request(pid, request) when is_pid(pid) do
    ref = Process.monitor(pid, alias: :demonitor)
    send(pid, {:"$gen_call", {self(), [:alias | ref]}, request})
    ref
  end
  def send_request(name, request) when is_atom(name), do: local_request(name, name, request)
  def send_request({:global, key}, request),
    do: ExNative.Native.ServerDirectory.send_request(ExNative.Native.GlobalDirectory, key, request)
  def send_request({name, host} = server, request) when is_atom(name) and is_atom(host) do
    if host == node(), do: local_request(name, server, request), else: ExNative.Native.ServerDirectory.failed_request(server, {:nodedown, host})
  end

  defp local_request(name, server, request) do
    case Process.whereis(name) do
      nil -> ExNative.Native.ServerDirectory.failed_request(server, :noproc)
      pid when is_pid(pid) -> send_request(pid, request)
    end
  end


  def send_request(server, request, label, ids) when is_map(ids),
    do: Map.put(ids, send_request(server, request), label)

  def wait_response(id, timeout), do: await_response(id, duration(timeout), :keep)
  def receive_response(id, timeout), do: await_response(id, duration(timeout), :cancel)

  defp duration(:infinity), do: :infinity
  defp duration(ms) when is_integer(ms) and ms >= 0 and ms <= 4294967295, do: ms
  defp duration({:abs, deadline}) when is_integer(deadline) do
    left = deadline - :erlang.monotonic_time(:millisecond)
    if left < 0, do: 0, else: duration(left)
  end
  defp duration(ms) when is_float(ms) and ms >= 0 and ms <= 4294967295, do: :erlang.error(:timeout_value)
  defp duration(_), do: :erlang.error(:badarg)

  defp await_response(id, timeout, policy) do
    receive do
      {[:alias | ^id], reply} -> finish_reply(id, reply)
      {:DOWN, ^id, _, server, reason} -> {:error, {reason, server}}
    after
      timeout ->
        if policy == :keep do
          :timeout
        else
          # A reply admitted before revocation still belongs to this request.
          Process.demonitor(id, [:flush])
          receive do
            {[:alias | ^id], reply} -> {:reply, reply}
          after
            0 -> :timeout
          end
        end
    end
  end

  def check_response(message, id) when is_reference(id) do
    case message do
      {[:alias | ^id], reply} -> finish_reply(id, reply)
      {:DOWN, ^id, _, server, reason} -> {:error, {reason, server}}
      _ -> :no_reply
    end
  end
  def check_response(_, _), do: :erlang.error(:badarg)

  defp finish_reply(id, reply) do
    Process.demonitor(id, [:flush])
    {:reply, reply}
  end

  def wait_response(ids, time, delete) when is_map(ids) and is_boolean(delete),
    do: await_any(ids, duration(time), delete, :keep)

  def receive_response(ids, time, delete) when is_map(ids) and is_boolean(delete),
    do: await_any(ids, duration(time), delete, :cancel)

  defp await_any(ids, _, _, _) when map_size(ids) == 0, do: :no_request
  defp await_any(ids, time, delete, policy) do
    receive do
      {[:alias | id], reply} when :erlang.is_map_key(id, ids) ->
        labeled(finish_reply(id, reply), id, ids, delete)
      {:DOWN, id, _, server, reason} when :erlang.is_map_key(id, ids) ->
        labeled({:error, {reason, server}}, id, ids, delete)
    after
      time ->
        if policy == :cancel do
          revoke_all(Map.keys(ids))
          flush_replies(ids)
        else
          :timeout
        end
    end
  end

  defp revoke_all([]), do: :ok
  defp revoke_all([id | rest]) when is_reference(id) do
    Process.demonitor(id, [:flush])
    revoke_all(rest)
  end
  defp revoke_all(_), do: :erlang.error(:badarg)

  defp flush_replies(ids) do
    receive do
      {[:alias | id], _} when :erlang.is_map_key(id, ids) -> flush_replies(ids)
    after
      0 -> :timeout
    end
  end

  def check_response(message, ids, delete) when is_map(ids) and is_boolean(delete) do
    case message do
      _ when map_size(ids) == 0 -> :no_request
      {[:alias | id], reply} when :erlang.is_map_key(id, ids) ->
        labeled(finish_reply(id, reply), id, ids, delete)
      {:DOWN, id, _, server, reason} when :erlang.is_map_key(id, ids) ->
        labeled({:error, {reason, server}}, id, ids, delete)
      _ -> :no_reply
    end
  end

  defp labeled(response, id, ids, delete) do
    label = Map.fetch!(ids, id)
    remaining = if delete, do: Map.delete(ids, id), else: ids
    {response, label, remaining}
  end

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

defmodule ExNative.Native.GlobalDirectory do
  @moduledoc false

  def whereis_name(key), do: :global.whereis_name(key)
  def register_name(key, pid), do: :global.register_name(key, pid)
  def unregister_name(key), do: :global.unregister_name(key)
  def send(key, message), do: :global.send(key, message)
end

defmodule ExNative.Std.Erlang.Global do
  @moduledoc false

  def send(key, message) do
    case :global.whereis_name(key) do
      :undefined -> exit({:badarg, {key, message}})
      pid when is_pid(pid) ->
        Kernel.send(pid, message)
        pid
    end
  end
end

defmodule ExNative.Native.ServerControl do
  @moduledoc false

  # sys dispatches a code change only while suspended. The module in the
  # request is part of the protocol, but gen_server calls its own callback.
  def change_code(module, command, state, mode) do
    case mode do
      :suspended ->
        {:change_code, _, old, extra} = command
        try do
          result(module.code_change(old, state, extra), state)
        catch
          :throw, value -> result(value, state)
          :exit, reason -> {:reply, {:error, {:EXIT, reason}}, state}
          :error, reason -> {:reply, {:error, {:EXIT, {reason, __STACKTRACE__}}}, state}
        end

      _ ->
        {:reply, {:error, {:unknown_system_msg, command}}, state}
    end
  end

  defp result({:ok, next}, _), do: {:reply, :ok, next}
  defp result(other, state), do: {:reply, {:error, other}, state}

  # A bare callback module may omit code_change/3. These are the call
  # sites in the pinned OTP system-message path, after the attempted call.
  def missing_change(module, {:change_code, _, old, extra}, state, :suspended) do
    stack = [
      {module, :code_change, [old, state, extra], []},
      {:gen_server, :system_code_change, 4, [file: ~c"gen_server.erl", line: 2668]},
      {:sys, :do_change_code, 5, [file: ~c"sys.erl", line: 1076]},
      {:sys, :do_cmd, 6, [file: ~c"sys.erl", line: 952]},
      {:sys, :handle_system_msg, 8, [file: ~c"sys.erl", line: 833]},
      {:proc_lib, :init_p_do_apply, 3, [file: ~c"proc_lib.erl", line: 333]}
    ]
    {:reply, {:error, {:EXIT, {:undef, stack}}}, state}
  end

  def missing_change(_, command, state, _), do: {:reply, {:error, {:unknown_system_msg, command}}, state}
end
