defmodule CallDirectory do
  def whereis_name({pid, :found}) do
    IO.puts("lookup")
    pid
  end
  def whereis_name({_, :missing}), do: :undefined
end

defmodule DirectoryServer do
  use GenServer
  @impl true
  def init(n), do: {:ok, n}
  @impl true
  def handle_call(:get, _, n), do: {:reply, n, n}

  defp timeout do
    IO.puts("timeout")
    5000
  end
  defp request do
    IO.puts("request")
    :get
  end

  def run do
    {:ok, pid} = GenServer.start(__MODULE__, 42)
    saved = {:via, CallDirectory, {pid, :found}}
    IO.inspect(GenServer.call(saved, request(), timeout()))
    IO.inspect(:gen_server.call(saved, :get))
    IO.inspect(GenServer.call({:via, CallDirectory, {pid, :found}}, :get))
    missing = {:via, CallDirectory, {pid, :missing}}
    try do
      GenServer.call(missing, :get)
    catch
      :exit, {:noproc, {GenServer, :call, [^missing, :get, 5000]}} -> IO.puts("missing elixir")
      :exit, _ -> IO.puts("wrong elixir")
    end
    try do
      :gen_server.call(missing, :get, 1000)
    catch
      :exit, {:noproc, {:gen_server, :call, [^missing, :get, 1000]}} -> IO.puts("missing erlang")
      :exit, _ -> IO.puts("wrong erlang")
    end
    :ok = GenServer.stop(pid)
    try do
      :gen_server.call(saved, :get)
    catch
      :exit, {:noproc, {:gen_server, :call, [^saved, :get]}} -> IO.puts("dead erlang")
      :exit, _ -> IO.puts("wrong dead")
    end
    try do
      GenServer.call(saved, :get)
    catch
      :exit, {:noproc, {GenServer, :call, [^saved, :get, 5000]}} -> IO.puts("dead elixir")
      :exit, _ -> IO.puts("wrong dead")
    end
  end
end
