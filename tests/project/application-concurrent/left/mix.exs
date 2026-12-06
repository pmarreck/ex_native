defmodule NativeConcurrentStartupProbe.Left.MixProject do
  use Mix.Project

  def project, do: [app: :probe_left, version: "0.1.0"]
  def application, do: [mod: {NativeConcurrentStartupProbe.Boot, :probe_left}]
end
