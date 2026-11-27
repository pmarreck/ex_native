defmodule EnvHelper.MixProject do
  use Mix.Project
  def project, do: [app: :env_helper, version: "0.1.0"]
  def application, do: [env: [mode: :fast, level: 1]]
end
