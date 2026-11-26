defmodule ExNative.PhoenixBenchmark.Endpoint do
  use Phoenix.Endpoint, otp_app: :exnative_phoenix_benchmark

  plug :reply

  defp reply(%Plug.Conn{method: "GET", request_path: "/"} = conn, _opts),
    do: reply(conn, 200, "ok\n")

  defp reply(conn, _opts), do: reply(conn, 404, "not found\n")

  defp reply(conn, status, body) do
    conn
    |> Plug.Conn.put_resp_header("content-type", "text/plain")
    |> Plug.Conn.put_resp_header("connection", "close")
    |> Plug.Conn.send_resp(status, body)
  end
end

defmodule ExNative.PhoenixBenchmark do
  use Application

  def start(_type, _args) do
    endpoint = ExNative.PhoenixBenchmark.Endpoint
    {:ok, supervisor} = Supervisor.start_link([endpoint], strategy: :one_for_one)
    {:ok, {_address, port}} = endpoint.server_info(:http)
    IO.puts(port)
    {:ok, supervisor}
  end
end
