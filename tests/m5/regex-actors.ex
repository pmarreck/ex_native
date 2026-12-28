defmodule RegexActors do
  use GenServer
  @compile {:no_warn_undefined, ExNative.Regex}

  def init(pattern), do: {:ok, pattern}

  def child_spec(pattern),
    do: %{id: __MODULE__, start: {GenServer, :start, [__MODULE__, pattern]}}

  def code_change(_old, pattern, _extra), do: {:ok, pattern}
  def handle_cast({:install, pattern}, _old), do: {:noreply, pattern}

  def handle_info({:read, owner}, pattern) when is_pid(owner) do
    send(owner, {:stored, pattern})
    {:noreply, pattern}
  end

  def terminate(_, pattern), do: IO.inspect({:stopped, Regex.match?(pattern, "Z")})

  def handle_call(text, _from, pattern) do
    {:reply, Regex.run(pattern, text), pattern}
  end

  def run do
    [source] = System.argv()
    pattern = Regex.compile!(source, "i")
    {:ok, pid} = GenServer.start(__MODULE__, pattern)
    IO.inspect(GenServer.call(pid, "A"))
    IO.inspect(GenServer.call(pid, "b"))
    # The cast and subsequent read come from the same process. Receiving
    # the replacement proves that the server installed it before the read.
    %{start: {GenServer, :start, [__MODULE__, saved]}} = child_spec(~r/^(Z)$/)
    {:ok, migrated} = code_change(1, saved, nil)
    :ok = GenServer.cast(pid, {:install, migrated})
    send(pid, {:read, self()})

    receive do
      {:stored, value} -> IO.inspect({saved === value, Regex.run(value, "Z")})
    end

    parent = self()
    spawn(fn -> send(parent, {:compiled, pattern}) end)

    receive do
      {:compiled, received} ->
        IO.inspect({pattern === received, received, Regex.run(received, "A")})
    end

    IO.inspect(Task.await(Task.async(fn -> Regex.run(pattern, "a") end)))
    Process.send_after(self(), {:later, pattern}, 0)

    receive do
      {:later, later} -> IO.inspect(Regex.run(later, "A"))
    end

    Process.put(:pattern, pattern)

    case Process.get(:pattern) do
      stored when is_struct(stored, Regex) -> IO.inspect(Regex.run(stored, "A"))
      _ -> IO.puts("missing pattern")
    end

    GenServer.stop(pid)
  end

  def selected do
    [source] = System.argv()
    original = Regex.compile!(source, "i")
    fast = ExNative.Regex.jit!(original)
    IO.inspect(ExNative.Regex.jit(~r/a\/b/i))
    IO.inspect({fast, original})
    parent = self()
    spawn(fn -> send(parent, {:compiled, fast}) end)

    receive do
      {:compiled, received} ->
        IO.inspect({fast === received, received, ExNative.Regex.run(received, "A")})
    end

    IO.inspect(Task.await(Task.async(fn -> ExNative.Regex.match?(fast, "b") end)))
    {:ok, pid} = GenServer.start(RegexJitServer, nil)
    :ok = GenServer.call(pid, {:install, fast})
    IO.inspect(GenServer.call(pid, "A"))
    IO.inspect(GenServer.call(pid, "b"))

    %{start: {GenServer, :start, [RegexJitServer, saved]}} =
      RegexJitServer.child_spec(ExNative.Regex.jit!(~r/^(Z)$/))

    {:ok, migrated} = RegexJitServer.code_change(1, saved, nil)
    :ok = GenServer.cast(pid, {:install, migrated})
    send(pid, {:read, self()})

    receive do
      {:stored, value} when is_struct(value, ExNative.Regex) ->
        IO.inspect({saved === value, ExNative.Regex.run(value, "Z")})
    end

    GenServer.stop(pid)

    :persistent_term.put(:pattern, fast)
    task = Task.async(fn -> ExNative.Regex.run(:persistent_term.get(:pattern), "A") end)
    IO.inspect(Task.await(task))

    watched(fn -> exit({:bad, original, fast}) end)
    watched(fn -> only(fast, source) end)
    watched(fn -> only(original.re_pattern, source) end)
    watched(fn -> only("text", source) end)
  end

  def only(value, "ok"), do: value

  defp watched(fun) do
    {pid, reference} = spawn_monitor(fun)

    receive do
      {:DOWN, ^reference, _, ^pid, {:function_clause, [{m, f, args, _} | _]}} ->
        IO.inspect({m, f, args})

      {:DOWN, ^reference, _, ^pid, reason} ->
        IO.inspect(reason)
    end
  end
end

defmodule RegexJitServer do
  use GenServer
  @compile {:no_warn_undefined, ExNative.Regex}

  def init(nil), do: {:ok, nil}
  def init(pattern) when is_struct(pattern, ExNative.Regex), do: {:ok, pattern}

  def child_spec(pattern),
    do: %{id: __MODULE__, start: {GenServer, :start, [__MODULE__, pattern]}}

  def code_change(_old, pattern, _extra), do: {:ok, pattern}
  def handle_cast({:install, pattern}, _old), do: {:noreply, pattern}

  def handle_info({:read, owner}, pattern)
      when is_pid(owner) and is_struct(pattern, ExNative.Regex) do
    send(owner, {:stored, pattern})
    {:noreply, pattern}
  end

  def terminate(_, pattern) when is_struct(pattern, ExNative.Regex),
    do: IO.inspect({:stopped, ExNative.Regex.match?(pattern, "Z")})

  def terminate(_, nil), do: :ok

  def handle_call({:install, pattern}, _from, nil), do: {:reply, :ok, pattern}

  def handle_call(text, _from, pattern)
      when is_binary(text) and is_struct(pattern, ExNative.Regex) do
    {:reply, ExNative.Regex.run(pattern, text), pattern}
  end
end
