defmodule RegexDefaults do
  use GenServer
  @compile {:no_warn_undefined, ExNative.Regex}

  @impl GenServer
  def init(pattern), do: {:ok, pattern}

  @impl GenServer
  def handle_call(:read, _, state), do: {:reply, state, state}

  # Observe the default handle_info/2 through its structured report. The
  # filter runs in the server before the next call from the same sender.
  def capture(
        %{
          msg:
            {:report,
             %{
               label: {GenServer, :no_handle_info},
               report: %{module: __MODULE__, message: {:unexpected, value}}
             }}
        },
        owner
      ) do
    send(owner, {:reported, value})
    :stop
  end

  def capture(_, _), do: :ignore

  def run do
    pattern = Regex.compile!(hd(System.argv()), "i")
    current = read(pattern, ~r/b/)
    IO.inspect({current === pattern, Regex.run(current, "A")})
  end

  def selected do
    fast = ExNative.Regex.jit!(Regex.compile!(hd(System.argv()), "i"))
    current = read(fast, ExNative.Regex.jit!(~r/b/))
    IO.inspect({current === fast, ExNative.Regex.run(current, "A")})
  end

  defp read(pattern, unexpected) do
    :ok = :logger.add_primary_filter(:pattern, {&__MODULE__.capture/2, self()})
    {:ok, pid} = GenServer.start(__MODULE__, pattern)
    send(pid, {:unexpected, unexpected})
    current = GenServer.call(pid, :read)
    :ok = GenServer.stop(pid)
    :ok = :logger.remove_primary_filter(:pattern)

    receive do
      {:reported, received} -> IO.inspect({received === unexpected, received})
    after
      0 -> IO.puts("missing report")
    end

    current
  end
end
