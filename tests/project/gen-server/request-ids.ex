defmodule RequestIds do
  def run do
    empty = :gen_server.reqids_new()
    IO.inspect({:gen_server.reqids_size(empty), :gen_server.reqids_to_list(empty)})
    first = make_ref()
    second = make_ref()
    one = :gen_server.reqids_add(first, {:work, 1}, empty)
    both = :gen_server.reqids_add(second, {:work, 1}, one)
    IO.inspect({:gen_server.reqids_size(one), :gen_server.reqids_size(both)})
    [{^first, label}] = :gen_server.reqids_to_list(one)
    IO.inspect(label)
    IO.inspect(Map.new(:gen_server.reqids_to_list(both)) === both)
    failure(fn -> :gen_server.reqids_add(first, :changed, both) end)
    failure(fn -> :gen_server.reqids_add(:invalid, 2, one) end)
    failure(fn -> :gen_server.reqids_add(second, 2, :invalid) end)
    failure(fn -> :gen_server.reqids_size(:invalid) end)
    failure(fn -> :gen_server.reqids_to_list(:invalid) end)
  end

  defp failure(callback) do
    callback.()
    IO.puts("unexpected success")
  catch
    :error, :badarg -> IO.puts("badarg")
  end
end
