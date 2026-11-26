import Config

config :logger, level: :warning

config :exnative_phoenix_benchmark, ExNative.PhoenixBenchmark.Endpoint,
  adapter: Bandit.PhoenixAdapter,
  server: true,
  http: [
    ip: {127, 0, 0, 1},
    port: 0,
    startup_log: false,
    http_2_options: [enabled: false],
    thousand_island_options: [num_acceptors: 1, num_connections: 1]
  ]
