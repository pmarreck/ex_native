defmodule NativeOtpFixture.MixProject do
  use Mix.Project

  def project do
    [app: :native_otp_fixture, version: "0.1.0", deps: [{:native_otp_dep, path: "dependency"}]]
  end

  def application do
    [mod: {NativeOtpFixture.Application, []}, env: [limit: 3]]
  end
end
