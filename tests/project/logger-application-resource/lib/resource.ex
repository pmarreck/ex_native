defmodule NativeLoggerResource do
  def main do
    IO.inspect(Application.spec(:logger, :applications))
    IO.inspect(Application.spec(:logger, :mod))
    IO.inspect(:application.get_key(:logger, :vsn))
    IO.inspect(Application.get_application(Logger))
    IO.inspect(:application.get_application(Logger.Formatter))
    IO.inspect(Enum.member?(Application.spec(:logger, :modules), Logger.Formatter))
    IO.inspect({Application.get_env(:logger, :handle_otp_reports),
                Application.get_env(:logger, :handle_sasl_reports)})
    :ok = Application.put_env(:logger, :handle_otp_reports, true)
    IO.inspect(Application.fetch_env(:logger, :handle_otp_reports))
    IO.puts("completed")
  end
end
