defmodule QualifiedRequest do
  def run do
    id = :gen_server.send_request({:missing, node()}, :ping)
    IO.inspect(:gen_server.wait_response(id, :infinity))
    other = :gen_server.send_request({:remote, :unconnected@host}, :ping)
    IO.inspect(:gen_server.receive_response(other, :infinity))
    expire = {:abs, :erlang.monotonic_time(:millisecond) - 1}
    ref = make_ref()
    IO.inspect(:gen_server.wait_response(ref, expire))
    IO.inspect(:gen_server.wait_response(:bad, 0))
    invalid(fn -> :gen_server.wait_response(ref, -1) end)
    invalid(fn -> :gen_server.receive_response(ref, 4294967296) end)
    invalid(fn -> :gen_server.check_response(:x, :bad) end)
    invalid(fn -> :gen_server.wait_response(ref, 0.0) end)
  end
  defp invalid(fun) do
    fun.()
    IO.puts("unexpected")
  catch
    :error, :badarg -> IO.puts("badarg")
    :error, :timeout_value -> IO.puts("timeout_value")
  end
end
