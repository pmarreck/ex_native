import Config

config :logger,
  default_handler: false,
  translators: [],
  handle_otp_reports: false,
  handle_sasl_reports: false,
  metadata: [boot: :configured],
  level: :debug
