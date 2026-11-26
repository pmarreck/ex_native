defmodule ExNativeHttpLoopback do
  def main do
    [port, count] = System.argv()
    {:ok, listener} =
      :gen_tcp.listen(String.to_integer(port),
        [:binary, active: false, packet: :raw, ip: {127, 0, 0, 1}])

    {:ok, bound_port} = :inet.port(listener)
    IO.puts(bound_port)
    serve(listener, String.to_integer(count))
    :ok = :gen_tcp.close(listener)
  end

  defp serve(_listener, remaining) when remaining <= 0, do: :ok

  defp serve(listener, remaining) do
    {:ok, socket} = :gen_tcp.accept(listener)
    case headers(socket, "") do
      {:ok, "GET / HTTP/1." <> _} ->
        :gen_tcp.send(socket,
          "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 3\r\nConnection: close\r\n\r\nok\n")

      {:ok, _} ->
        :gen_tcp.send(socket,
          "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: 10\r\nConnection: close\r\n\r\nnot found\n")

      :incomplete ->
        :ok
    end

    :ok = :gen_tcp.close(socket)
    serve(listener, remaining - 1)
  end

  defp headers(socket, previous) do
    cond do
      byte_size(previous) > 8192 ->
        :incomplete

      String.contains?(previous, "\r\n\r\n") ->
        {:ok, previous}

      true ->
        case :gen_tcp.recv(socket, 0, 1000) do
          {:ok, more} -> headers(socket, previous <> more)
          {:error, _} -> :incomplete
        end
    end
  end
end
