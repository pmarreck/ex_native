defmodule InvalidAddress do
  def run do
    target = {:service, {:x, 1}}
    invalid(fn -> GenServer.call(target, :read) end)
    invalid(fn -> :gen_server.cast(target, :add) end)
    invalid(fn -> GenServer.stop(target) end)
    invalid(fn -> :gen_server.stop(target) end)
    invalid(fn -> :sys.get_state(target) end)
    try do
      :gen_server.call(target, :read)
    catch
      :exit, {{:function_clause, [{m, f, _, location} | _]}, {:gen_server, :call, [^target, :read]}} ->
        IO.inspect({m, f, location})
    end
  end

  defp invalid(fun) do
    fun.()
    IO.puts("unexpected")
  catch
    :error, :function_clause -> IO.puts("invalid")
  end
end
