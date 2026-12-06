defmodule NativeConcurrentStartupProbe.Right.MixProject do
  use Mix.Project

  def project, do: [app: :probe_right, version: "0.1.0"]
  def application, do: [mod: {NativeConcurrentStartupProbe.Boot, :probe_right}]
end
