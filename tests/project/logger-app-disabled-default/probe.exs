:ok = :logger.set_primary_config(:level, :none)
case Application.stop(:logger) do
  :ok -> :ok
  {:error, {:not_started, :logger}} -> :ok
end
_ = :logger.remove_handler(:default)
NativeLoggerBoot.main()
