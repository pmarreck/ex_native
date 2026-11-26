Application.load(:exnative_phoenix)

repo = ExNativePhoenix.Repo
settings = Application.fetch_env!(:exnative_phoenix, repo)
settings = Keyword.put(settings, :socket_dir, System.fetch_env!("PGHOST"))
Application.put_env(:exnative_phoenix, repo, settings)
:ok = ExNativePhoenix.Reference.migrate()

endpoint = ExNativePhoenixWeb.Endpoint
settings = Application.fetch_env!(:exnative_phoenix, endpoint)
settings = Keyword.merge(settings, server: true, http: [ip: {127, 0, 0, 1}, port: 0])
Application.put_env(:exnative_phoenix, endpoint, settings)
port = ExNativePhoenix.Reference.start()
IO.puts("EXN_PHOENIX_READY #{port}")
"stop\n" = IO.gets("")
