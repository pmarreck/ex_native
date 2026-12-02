defmodule NativeAppStartup.Dependency.MixProject do
  use Mix.Project

  def project, do: [app: :native_app_dep, version: "0.1.0"]
  def application, do: [mod: {NativeAppStartup.Dependency, []}]
end
