defmodule FailingServer do
  use GenServer
  @impl GenServer
  def init(arg), do: {:ok, arg}

  def run do
    {:ok, pid} = GenServer.start(__MODULE__, :ready, name: :test_server)
    ref = Process.monitor(pid)
    try do
      GenServer.call(pid, :unhandled)
    catch
      :exit, {{%RuntimeError{message: msg}, [{module, name, arity, _} | tail]}, {GenServer, :call, [^pid, :unhandled, 5000]}} ->
        IO.inspect({module, name, arity})
        CrashFrames.call(tail)
        IO.puts(msg)
      :exit, _reason -> IO.puts("unexpected exit")
    end
    receive do
      {:DOWN, ^ref, :process, ^pid, {%RuntimeError{message: text}, [_ | tail]}} ->
        IO.puts(text)
        CrashFrames.call(tail)
      {:DOWN, ^ref, :process, ^pid, _} -> IO.puts("wrong monitor")
    end
    IO.inspect(Process.alive?(pid))
  end
end

defmodule MatchServer do
  use GenServer
  @impl GenServer
  def init(arg), do: {:ok, arg}
  @impl GenServer
  def handle_call(:boom, _, state) do
    {:ok, n} = state
    {:reply, n, state}
  end

  def run do
    {:ok, pid} = GenServer.start(__MODULE__, :bad)
    ref = Process.monitor(pid)
    try do
      GenServer.call(pid, :boom)
    catch
      :exit, {{{:badmatch, term = :bad}, [{MatchServer, :handle_call, 3, point} | tail]}, {GenServer, :call, [^pid, :boom, 5000]}} ->
        IO.inspect({:call, term})
        CrashFrames.location(point)
        CrashFrames.call(tail)
      :exit, _ -> IO.puts("call failed")
    end
    receive do
      {:DOWN, ^ref, :process, ^pid, {{:badmatch, term = :bad}, [{MatchServer, :handle_call, 3, point} | tail]}} ->
        IO.inspect({:down, term})
        CrashFrames.location(point)
        CrashFrames.call(tail)
      {:DOWN, ^ref, :process, ^pid, _} -> IO.puts("wrong monitor")
    end
    observe(:unexpected)
  end

  # The caller and monitor discover the value from the failure itself.
  defp observe(initial) do
    {:ok, pid} = :gen_server.start(__MODULE__, initial, [])
    ref = :erlang.monitor(:process, pid)
    try do
      :gen_server.call(pid, :boom)
    catch
      :exit, {{{:badmatch, value}, [_ | _]}, {:gen_server, :call, [^pid, :boom]}} ->
        IO.inspect({:call_value, value})
      :exit, _ -> IO.puts("wrong call value")
    end
    receive do
      {:DOWN, ^ref, :process, ^pid, {{:badmatch, value}, [_ | _]}} ->
        IO.inspect({:monitor_value, value})
      {:DOWN, ^ref, :process, ^pid, _} -> IO.puts("wrong monitor value")
    end
  end
end

defmodule RaisingServer do
  use GenServer
  @impl GenServer
  def init(arg), do: {:ok, arg}
  @impl GenServer
  def handle_call(:boom, _, _), do: fail()
  @impl GenServer
  def handle_cast(:fail, _), do: raise("cast failed")
  defp fail, do: raise(ArgumentError, "call failed")

  def run do
    {:ok, pid} = :gen_server.start(__MODULE__, :state, [])
    try do
      :gen_server.call(pid, :boom)
    catch
      :exit, {{%ArgumentError{message: msg}, [{module, name, arity, point} | tail]}, {:gen_server, :call, [^pid, :boom]}} ->
        IO.inspect({module, name, arity, msg})
        CrashFrames.location(point)
        CrashFrames.call(tail)
      :exit, _reason -> IO.puts("unexpected exit")
    end
    {:ok, pid2} = GenServer.start(__MODULE__, :state)
    ref = Process.monitor(pid2)
    :ok = :gen_server.cast(pid2, :fail)
    receive do
      {:DOWN, ^ref, :process, ^pid2, {%RuntimeError{message: msg}, [{module, name, arity, point} | tail]}} ->
        IO.inspect({module, name, arity, msg})
        CrashFrames.location(point)
        CrashFrames.cast(tail)
      {:DOWN, ^ref, :process, ^pid2, _} -> IO.puts("wrong monitor")
    end
  end
end

defmodule ServerCrashes do
  def run do
    FailingServer.run()
    MatchServer.run()
    RaisingServer.run()
    CallbackReturns.run()
    EventCrash.run(:crash)
    EventCrash.run(:next)
    EventCrash.run(:expired)
    LifecycleCrash.run()
    CrashFrames.erlang(:fail, :failed)
    CrashFrames.erlang(:detail, {:failed, 42})
    CrashFrames.erlang(:other, :other)
    CrashFrames.erlang(:math, :badarith)
    CallbackBoundary.run()
    StopReport.run(:ok)
    StopReport.run(:failure)
    StopReport.stop(:shutdown)
    StopReport.stop({:shutdown, :planned})
    StopReport.stop({:shutdown, :unexpected, 3})
    StopReport.stop(:timeout)
    StopReport.stop(:noproc)
    StopReport.stop({:bad_return_value, :bogus})
    StopReport.stop({:timeout, {GenServer, :call, [:name, :request]}})
    BuiltinCrash.run(:divide)
    BuiltinCrash.run(:element)
    BuiltinCrash.run(:length)
    BuiltinCrash.run(:badmap)
    ClientDepth.run()
  end
end

defmodule CallbackReturns do
  use GenServer
  @impl GenServer
  def init(:invalid), do: throw(:wrong)
  def init(n), do: throw({:ok, n, {:continue, 2}})
  @impl GenServer
  def handle_continue(step, n), do: throw({:noreply, n + step})
  @impl GenServer
  def handle_cast(:done, n), do: throw({:stop, :normal, n})
  def handle_cast(:add, n), do: throw({:noreply, n + 4})
  @impl GenServer
  def handle_info(:inc, n), do: throw({:noreply, n + 8})
  @impl GenServer
  def handle_call(:manual, from, n) do
    :ok = :gen_server.reply(from, n)
    throw({:noreply, n, {:continue, 32}})
  end
  def handle_call(:local, _, n) do
    try do
      throw({:reply, :hidden, {:local, n}})
    catch
      _ -> {:reply, :caught, n}
    end
  end
  def handle_call(:read, _, n), do: answer(n)
  def handle_call(:bad, _, _), do: throw(:wrong)
  def handle_call(:regular, _, n), do: {:reply, n, n}
  defp answer(n), do: throw({:reply, {:read, n}, n + 16})

  def run do
    IO.inspect(:gen_server.start(__MODULE__, :invalid, []))
    {:ok, pid} = :gen_server.start(__MODULE__, 1, [])
    ref = Process.monitor(pid)
    :ok = :gen_server.cast(pid, :add)
    send(pid, :inc)
    IO.inspect(GenServer.call(pid, :read))
    IO.inspect(:gen_server.call(pid, :regular))
    IO.inspect(GenServer.call(pid, :local))
    IO.inspect(:gen_server.call(pid, :manual))
    IO.inspect(:gen_server.call(pid, :regular))
    try do
      GenServer.call(pid, :bad)
    catch
      :exit, {{:bad_return_value, :wrong}, {GenServer, :call, [^pid, :bad, 5000]}} -> IO.puts("bad return")
      :exit, _ -> IO.puts("unexpected exit")
    end
    receive do
      {:DOWN, ^ref, :process, ^pid, {:bad_return_value, :wrong}} -> IO.puts("monitor")
      {:DOWN, ^ref, :process, ^pid, _} -> IO.puts("wrong monitor")
    end
    {:ok, next} = GenServer.start(__MODULE__, 0)
    down = Process.monitor(next)
    :ok = GenServer.cast(next, :done)
    receive do
      {:DOWN, ^down, :process, ^next, reason} -> IO.inspect(reason == :normal)
    end
    {:ok, other} = :gen_server.start(__MODULE__, 0, [])
    watch = Process.monitor(other)
    send(other, :unknown)
    receive do
      {:DOWN, ^watch, :process, ^other, {:function_clause, [{CallbackReturns, :handle_info, [:unknown, 2], _} | _]}} -> IO.puts("function arguments")
      {:DOWN, ^watch, :process, ^other, _} -> IO.puts("wrong frame")
    end
  end
end

defmodule CrashFrames do
  def erlang(request, expected) do
    {:ok, pid} = :gen_server.start(:failed_server, :ready, [])
    ref = Process.monitor(pid)
    try do
      :gen_server.call(pid, request)
    catch
      :exit, {{^expected, [{:failed_server, :handle_call, 3, point} | tail]}, {:gen_server, :call, [^pid, ^request]}} ->
        location(point)
        call(tail)
      :exit, _ -> IO.puts("wrong Erlang callback exit")
    end
    receive do
      {:DOWN, ^ref, :process, ^pid, {^expected, [{:failed_server, :handle_call, 3, point} | tail]}} ->
        location(point)
        call(tail)
      {:DOWN, ^ref, :process, ^pid, _} -> IO.puts("wrong Erlang monitor exit")
    end
  end

  def location([{:file, file}, {:line, line} | extra]) do
    IO.inspect({:source, file, line, extra})
  end

  def call(tail) do
    IO.inspect({:call_frames, tail === [
      {:gen_server, :try_handle_call, 4, [file: ~c"gen_server.erl", line: 2470]},
      {:gen_server, :handle_msg, 3, [file: ~c"gen_server.erl", line: 2499]},
      {:proc_lib, :init_p_do_apply, 3, [file: ~c"proc_lib.erl", line: 333]}
    ]})
  end

  def cast(tail) do
    IO.inspect({:cast_frames, tail === [
      {:gen_server, :try_handle_cast, 3, [file: ~c"gen_server.erl", line: 2460]},
      {:gen_server, :handle_msg, 3, [file: ~c"gen_server.erl", line: 2418]},
      {:proc_lib, :init_p_do_apply, 3, [file: ~c"proc_lib.erl", line: 333]}
    ]})
  end
end

defmodule EventCrash do
  use GenServer
  @impl GenServer
  def init(arg), do: {:ok, arg}
  @impl GenServer
  def handle_info(:crash, _), do: raise("info failed")
  def handle_info(:next, state), do: {:noreply, state, {:continue, :fail}}
  def handle_info(:expired, state), do: {:noreply, state, 0}
  def handle_info(:timeout, _), do: raise("timeout failed")
  @impl GenServer
  def handle_continue(:fail, _), do: raise("continue failed")
  def run(request) do
    {:ok, pid} = GenServer.start(__MODULE__, :ready)
    ref = Process.monitor(pid)
    send(pid, request)
    receive do
      {:DOWN, ^ref, :process, ^pid, {%RuntimeError{message: msg}, [{__MODULE__, function, 2, _} | tail]}} ->
        IO.inspect({msg, function, tail === callers(request)})
      {:DOWN, ^ref, :process, ^pid, _} -> IO.puts("wrong monitor")
    end
  end

  defp callers(:next) do
    [
      {:gen_server, :try_handle_continue, 3, [file: ~c"gen_server.erl", line: 2424]},
      {:gen_server, :loop, 4, [file: ~c"gen_server.erl", line: 2291]},
      {:proc_lib, :init_p_do_apply, 3, [file: ~c"proc_lib.erl", line: 333]}
    ]
  end

  defp callers(_) do
    [
      {:gen_server, :try_handle_info, 3, [file: ~c"gen_server.erl", line: 2434]},
      {:gen_server, :handle_msg, 3, [file: ~c"gen_server.erl", line: 2420]},
      {:proc_lib, :init_p_do_apply, 3, [file: ~c"proc_lib.erl", line: 333]}
    ]
  end
end

defmodule LifecycleCrash do
  use GenServer
  @impl GenServer
  def init(:raise), do: raise("bad init")
  def init(_), do: {:ok, :done}

  @impl GenServer
  def terminate(_reason, :done), do: raise("bad stop")

  def run do
    case GenServer.start(__MODULE__, :raise) do
      {:error, {%RuntimeError{message: reason}, [{__MODULE__, :init, 1, _} | tail]}} ->
        IO.inspect({reason, tail === [
          {:gen_server, :init_it, 2, [file: ~c"gen_server.erl", line: 2276]},
          {:gen_server, :init_it, 6, [file: ~c"gen_server.erl", line: 2236]},
          {:proc_lib, :init_p_do_apply, 3, [file: ~c"proc_lib.erl", line: 333]}
        ]})
      _ -> IO.puts("wrong startup")
    end
    {:ok, pid} = GenServer.start(__MODULE__, :ok)
    ref = Process.monitor(pid)
    try do
      GenServer.stop(pid)
    catch
      :exit, {{%RuntimeError{message: text}, [{__MODULE__, :terminate, 2, _} | tail]}, {GenServer, :stop, [^pid, :normal, :infinity]}} ->
        IO.inspect({:stop, text, tail === shutdown()})
      :exit, _ -> IO.puts("wrong exit")
    end
    receive do
      {:DOWN, ^ref, :process, ^pid, {%RuntimeError{message: text}, [{__MODULE__, :terminate, 2, _} | tail]}} ->
        IO.inspect({:down, text, tail === shutdown()})
      {:DOWN, ^ref, :process, ^pid, _} -> IO.puts("wrong stop reason")
    end
    {:ok, other} = :gen_server.start(__MODULE__, :ok, [])
    try do
      :gen_server.stop(other)
    catch
      :exit, {%RuntimeError{message: text}, [{__MODULE__, :terminate, 2, _} | tail]} ->
        IO.inspect({:bare_stop, text, tail === shutdown()})
      :exit, _ -> IO.puts("wrong bare exit")
    end
  end

  defp shutdown do
    [
      {:gen_server, :try_terminate, 3, [file: ~c"gen_server.erl", line: 2482]},
      {:gen_server, :terminate, 9, [file: ~c"gen_server.erl", line: 2733]},
      {:proc_lib, :init_p_do_apply, 3, [file: ~c"proc_lib.erl", line: 333]}
    ]
  end
end

defmodule CallbackBoundary do
  use GenServer
  @impl GenServer
  def init(n), do: {:ok, n}

  @impl GenServer
  def handle_call(:boom, _, _), do: raise("async failed")
  def handle_call(:leave, _, _), do: exit(:leaving)
  def handle_call(:caught, _, state) do
    try do
      raise "caught"
    rescue
      RuntimeError -> {:reply, length(__STACKTRACE__), state}
    end
  end

  def handle_call(:deep, _, state), do: {:reply, first(), state}

  defp first, do: {:first, second()}
  defp second, do: {:second, third()}
  defp third, do: {:third, fourth()}
  defp fourth, do: {:fourth, fifth()}
  defp fifth, do: {:fifth, sixth()}
  defp sixth, do: raise("deep failure")

  def argument(:fail), do: raise("argument failed")
  def argument(value), do: value

  def parent(mode) do
    try do
      GenServer.start(__MODULE__, argument(mode))
    rescue
      RuntimeError ->
        case __STACKTRACE__ do
          [{__MODULE__, :argument, 1, _}, {__MODULE__, :parent, 1, _} | _] -> IO.puts("startup caller retained")
          _ -> IO.puts("lost startup caller")
        end
    end
  end

  defp depth do
    {:ok, pid} = GenServer.start(__MODULE__, 2)
    try do
      GenServer.call(pid, :deep)
    catch
      :exit, {{%RuntimeError{}, [
        {__MODULE__, :sixth, 0, _},
        {__MODULE__, :fifth, 0, _},
        {__MODULE__, :fourth, 0, _},
        {__MODULE__, :third, 0, _},
        {__MODULE__, :second, 0, _},
        {__MODULE__, :first, 0, _},
        {__MODULE__, :handle_call, 3, _},
        {:gen_server, :try_handle_call, 4, _}
      ]}, {GenServer, :call, [^pid, :deep, 5000]}} -> IO.puts("depth eight")
      :exit, _ -> IO.puts("wrong depth")
    end
  end

  def run do
    parent(:fail)
    depth()
    {:ok, pid} = GenServer.start(__MODULE__, 0)
    IO.inspect({:caught_depth, GenServer.call(pid, :caught)})
    ref = :gen_server.send_request(pid, :boom)
    case :gen_server.receive_response(ref, :infinity) do
      {:error, {{%RuntimeError{message: msg}, [{__MODULE__, :handle_call, 3, _} | tail]}, ^pid}} ->
        IO.inspect({:alias_failure, msg})
        CrashFrames.call(tail)
      _ -> IO.puts("wrong alias failure")
    end

    {:ok, another} = GenServer.start(__MODULE__, 1)
    watch = Process.monitor(another)
    try do
      GenServer.call(another, :leave)
    catch
      :exit, {:leaving, {GenServer, :call, [^another, :leave, 5000]}} -> IO.puts("plain exit")
      :exit, _ -> IO.puts("wrong call exit")
    end
    receive do
      {:DOWN, ^watch, :process, ^another, :leaving} -> IO.puts("plain monitor")
      {:DOWN, ^watch, :process, ^another, _} -> IO.puts("wrong exit reason")
    end
  end
end

defmodule StopReport do
  use GenServer
  @impl GenServer
  def init(value), do: {:ok, value}
  @impl GenServer
  def handle_cast(:finish, state), do: {:stop, :normal, state}
  def handle_cast({:close, :noproc}, _), do: exit(:noproc)
  def handle_cast({:close, reason}, state), do: {:stop, reason, state}
  @impl GenServer
  def terminate(:normal, :failure), do: raise("failed to finish")
  def terminate(_, _), do: :ok

  def stop(reason) do
    {:ok, pid} = GenServer.start(__MODULE__, :closing)
    ref = Process.monitor(pid)
    GenServer.cast(pid, {:close, reason})
    receive do
      {:DOWN, ^ref, :process, ^pid, ^reason} -> IO.inspect({:closed, reason})
      {:DOWN, ^ref, :process, ^pid, _} -> IO.puts("wrong closing reason")
    end
  end

  def run(initial) do
    {:ok, pid} = GenServer.start(__MODULE__, initial)
    ref = Process.monitor(pid)
    GenServer.cast(pid, :finish)
    receive do
      {:DOWN, ^ref, :process, ^pid, :normal} -> IO.puts("finished normally")
      {:DOWN, ^ref, :process, ^pid, {%RuntimeError{message: text}, _}} -> IO.puts(text)
      {:DOWN, ^ref, :process, ^pid, _} -> IO.puts("unexpected end")
    end
  end
end

defmodule ClientDepth do
  def run do
    {:ok, pid} = GenServer.start(CallbackBoundary, 9)
    try do
      first(pid)
    catch
      :exit, {:leaving, {:gen_server, :call, [^pid, :leave, :infinity]}} -> IO.puts("client depth eight")
      :exit, _ -> IO.puts("wrong client exit")
    end
  end

  # Each tuple keeps one real caller. Only six fit after the OTP frames.
  defp first(pid), do: {:first, second(pid)}
  defp second(pid), do: {:second, third(pid)}
  defp third(pid), do: {:third, fourth(pid)}
  defp fourth(pid), do: {:fourth, fifth(pid)}
  defp fifth(pid), do: {:fifth, sixth(pid)}
  defp sixth(pid), do: {:sixth, seventh(pid)}
  defp seventh(pid), do: :gen_server.call(pid, :leave, :infinity)
end

defmodule BuiltinCrash do
  use GenServer

  @impl GenServer
  def init(x), do: {:ok, x}

  @impl GenServer
  def handle_call(:divide, _, x), do: {:reply, div(1, x), x}
  def handle_call(:element, _, x), do: {:reply, :erlang.element(x, {:a, :b}), x}
  def handle_call(:length, _, x), do: {:reply, :erlang.length(x), x}
  def handle_call(:badmap, _, x), do: {:reply, :erlang.map_size(x), x}

  def run(request) do
    {:ok, pid} = GenServer.start(__MODULE__, 0)
    ref = Process.monitor(pid)
    try do
      GenServer.call(pid, request)
    catch
      :exit, {failure, {GenServer, :call, [^pid, ^request, 5000]}} -> check(failure)
      :exit, _ -> IO.puts("wrong builtin call")
    end
    receive do
      {:DOWN, ^ref, :process, ^pid, reason} -> check(reason)
      _ -> IO.puts("wrong builtin monitor")
    end
  end

  defp check({reason, [
    {:erlang, op, args, [error_info: %{module: :erl_erts_errors}]},
    {__MODULE__, :handle_call, 3, point} | tail
  ]}) do
    IO.inspect({:builtin, reason, op, args})
    CrashFrames.location(point)
    CrashFrames.call(tail)
  end
  defp check(_), do: IO.puts("wrong builtin reason")
end
