defmodule NativeConcurrentStartupProbe.Base.MixProject do
  use Mix.Project

  def project, do: [app: :probe_base, version: "0.1.0"]
  def application, do: [mod: {NativeConcurrentStartupProbe.Boot, :probe_base}]
end
