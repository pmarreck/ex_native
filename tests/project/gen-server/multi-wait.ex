defmodule MultiWait do
  defp check(timeout) do
    try do
      IO.inspect(:gen_server.multi_call([node()], :missing, :test, timeout))
    catch
      :error, :function_clause -> IO.puts("bad timeout")
      :error, :badarg -> IO.puts("timer range")
      :error, _ -> IO.puts("wrong error")
    end
  end
  def run do
    check(-1)
    check(:bad)
    check(4_294_967_296)
    check(9_000_000_000_000)
    check(9_223_372_035_001)
    check(9_223_372_036_854)
    check(9_223_372_036_854_775_807)
    check(:infinity)
  end
end
