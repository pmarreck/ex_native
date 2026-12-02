defmodule NativeOtpFixture.Dependency.MixProject do
  use Mix.Project

  def project, do: [app: :native_otp_dep, version: "0.1.0"]
  def application, do: [mod: {NativeOtpFixture.Dependency.Application, []}]
end
