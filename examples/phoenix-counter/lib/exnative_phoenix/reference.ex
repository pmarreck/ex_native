# SPDX-License-Identifier: MIT
defmodule ExNativePhoenix.Reference do
  @app :exnative_phoenix
  @endpoint ExNativePhoenixWeb.Endpoint

  def migrate do
    Application.load(@app)

    for repo <- Application.fetch_env!(@app, :ecto_repos) do
      {:ok, _, _} = Ecto.Migrator.with_repo(repo, &Ecto.Migrator.run(&1, :up, all: true))
    end

    :ok
  end

  def start do
    Application.load(@app)
    config = Application.fetch_env!(@app, @endpoint)
    http = config |> Keyword.get(:http, []) |> Keyword.put(:ip, {127, 0, 0, 1})
    http = Keyword.put_new(http, :port, 4000)
    url = [host: "localhost", port: Keyword.fetch!(http, :port), scheme: "http"]
    config = Keyword.merge(config, server: true, http: http, url: url)
    Application.put_env(@app, @endpoint, config)
    {:ok, _} = Application.ensure_all_started(@app)
    {:ok, {_, port}} = @endpoint.server_info(:http)
    port
  end

  def main do
    port = start()
    IO.puts("LiveView counter: http://localhost:#{port}/counter")
    Process.sleep(:infinity)
  end
end
