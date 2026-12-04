import Config
config :native_env, greeting: "hello", limits: [max: 10, min: 1], mode: :auto
config :env_helper, level: 3
config :elixir, time_zone_database: EnvHelper
