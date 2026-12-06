defmodule NativeApplicationStop.MixProject do
  use Mix.Project

  def project, do: [app: :native_application_stop, version: "0.1.0"]

  def application do
    [mod: {NativeApplicationStop.App, []}, env: [kept: 17]]
  end
end
