defmodule ForwardGlobal do
  def run do
    missing({:global, :absent})
    missing({:global, {:key, 1}})
    missing({:service, :unconnected@host})
  end

  defp missing(server) do
    IO.inspect(GenServer.whereis(server))
    request = :gen_server.send_request(server, :ping)
    IO.inspect(:gen_server.wait_response(request, 0))
  end
end
