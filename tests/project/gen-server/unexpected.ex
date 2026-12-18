defmodule Quiet do
  use GenServer

  @impl GenServer
  def init(arg), do: {:ok, arg}

  @impl GenServer
  def handle_call(:read, _, state), do: {:reply, state, state}

  def capture(%{level: :error, msg: {:report, %{label: {GenServer, :no_handle_info},
                  report: %{module: Quiet, name: name, message: {:unrecognized, 5}}} = report},
                meta: %{domain: [:otp, :elixir], error_logger: %{tag: :error_msg}, report_cb: callback}}, owner) do
    {~c"~p ~p received unexpected message in handle_info/2: ~p~n",
      [Quiet, ^name, {:unrecognized, 5}]} = callback.(report)
    send(owner, {:reported, name})
    :stop
  end
  def capture(_, owner) do
    send(owner, :other)
    :stop
  end

  def main do
    :ok = :logger.add_primary_filter(:observe, {&Quiet.capture/2, self()})
    {:ok, named} = GenServer.start(__MODULE__, 10, name: :quiet)
    check(named, :quiet)
    {:ok, unnamed} = GenServer.start(__MODULE__, 20)
    check(unnamed, unnamed)
    :ok = :logger.remove_primary_filter(:observe)
  end

  defp check(pid, expected) do
    send(pid, {:unrecognized, 5})
    IO.inspect(GenServer.call(pid, :read))
    :ok = GenServer.stop(pid)
    receive do
      {:reported, ^expected} -> IO.puts("reported")
      _ -> IO.puts("wrong event")
    after
      0 -> IO.puts("unreported")
    end
  end
end
