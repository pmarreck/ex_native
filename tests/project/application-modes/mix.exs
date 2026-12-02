defmodule ExNativeApplicationModes.MixProject do
  use Mix.Project
  def project, do: [app: :exnative_application_modes, version: "0.1.0"]
  def application, do: [mod: {ExNativeApplicationModes.Boot, []}]
end
