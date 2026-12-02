defmodule NativeOtpFixture.Application do
  @behaviour Application

  def start(:normal, []) do
    IO.puts("application started")
    observer = Application.fetch_env!(:native_otp_fixture, :observer)

    Supervisor.start_link(
      [
        %{id: :first, start: {NativeOtpFixture.Worker, :start_link, [observer, :job_first]}},
        %{id: :second, start: {NativeOtpFixture.Worker, :start_link, [observer, :job_second]}}
      ],
      strategy: :one_for_one
    )
  end

  def stop(_state), do: :ok
end
