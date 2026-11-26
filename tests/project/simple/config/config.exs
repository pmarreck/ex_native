import Config
config :native_project, :seed, if(config_env() == :test, do: 17, else: 13)
