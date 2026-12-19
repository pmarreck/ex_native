defmodule CancelMany do
  def run do
    owner = self()
    pid = spawn(fn -> hold(owner) end)
    a = :gen_server.send_request(pid, :first)
    b = :gen_server.send_request(pid, :second)
    keep = :gen_server.send_request(pid, :outside)
    ids = :gen_server.reqids_add(a, :a, :gen_server.reqids_new())
    ids = :gen_server.reqids_add(b, :b, ids)
    receive do
      :held -> :ok
    end
    IO.inspect(:gen_server.wait_response(ids, 0, true))
    IO.inspect(:gen_server.receive_response(ids, 0, false))
    send(pid, :release)
    receive do
      :sent -> :ok
    end
    IO.inspect(:gen_server.wait_response(a, 0))
    IO.inspect(:gen_server.wait_response(b, 0))
    IO.inspect(:gen_server.receive_response(keep, 0))
    receive do
      _ -> IO.puts("leaked")
    after
      0 -> IO.puts("clean")
    end
    send(pid, :finish)
  end

  defp hold(owner) do
    first = caller(:first)
    second = caller(:second)
    other = caller(:outside)
    :ok = :gen_server.reply(other, :kept)
    send(owner, :held)
    receive do
      :release -> :ok
    end
    :ok = :gen_server.reply(first, :late)
    :ok = :gen_server.reply(second, :late)
    send(owner, :sent)
    receive do
      :finish -> :ok
    end
  end

  defp caller(tag) do
    receive do
      {:"$gen_call", from, ^tag} -> from
    end
  end
end
