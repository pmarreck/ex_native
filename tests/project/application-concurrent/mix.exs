defmodule NativeConcurrentStartupProbe.MixProject do
  use Mix.Project

  def project do
    [
      app: :probe_root,
      version: "0.1.0",
      deps: [
        {:probe_base, path: "base"},
        {:probe_left, path: "left"},
        {:probe_right, path: "right"}
      ]
    ]
  end

  def application, do: [mod: {NativeConcurrentStartupProbe.Boot, :probe_root}]
end
