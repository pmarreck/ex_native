defmodule GroupLimits do
  def run do
    empty = :gen_server.reqids_new()
    invalid(fn -> :gen_server.send_request(self(), :ping, :label, :bad) end)
    invalid(fn -> :gen_server.wait_response(empty, 0, :bad) end)
    invalid(fn -> :gen_server.receive_response(:bad, 0, false) end)
    invalid(fn -> :gen_server.check_response(:other, empty, :bad) end)
    invalid(fn -> :gen_server.wait_response(empty, -1, true) end)
    invalid(fn -> :gen_server.receive_response(%{invalid: 1}, 0, true) end)
    receive do
      _ -> IO.puts("unexpected message")
    after
      0 -> IO.puts("clean")
    end
  end
  defp invalid(fun) do
    fun.()
    IO.puts("unexpected success")
  catch
    :error, :function_clause -> IO.puts("function clause")
    :error, :badarg -> IO.puts("badarg")
  end
end
