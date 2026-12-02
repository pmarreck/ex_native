defmodule NativeAppStartup.MixProject do
  use Mix.Project

  def project, do: [app: :native_app_startup, version: "0.1.0", deps: [{:native_app_dep, path: "dependency"}]]
  def application, do: [mod: {NativeAppStartup.Boot, 17}, env: [enabled: false]]
end
