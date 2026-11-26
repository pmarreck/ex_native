defmodule ExNative.PhoenixBenchmark.MixProject do
  use Mix.Project

  def project do
    [
      app: :exnative_phoenix_benchmark,
      version: "0.1.0",
      elixir: "~> 1.20",
      deps: [{:phoenix, "1.8.17"}, {:bandit, "1.15.0"}]
    ]
  end

  def application do
    [extra_applications: [:logger], mod: {ExNative.PhoenixBenchmark, []}]
  end
end
