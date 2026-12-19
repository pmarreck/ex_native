defmodule TaggedReply do
  def run do
    :ok = :gen_server.reply({self(), :label}, 1)
    receive do
      {:label, n} -> IO.inspect(n)
    end
    ref = make_ref()
    :ok = :gen_server.reply({self(), [:ordinary | ref]}, 2)
    receive do
      {[:ordinary | ^ref], n} -> IO.inspect(n)
    end
    try do
      :gen_server.reply(:invalid, 3)
    catch
      :error, :function_clause -> IO.puts("invalid")
    end
  end
end
