defmodule CallbackTrace.MixProject do
  use Mix.Project
  def project, do: [app: :callback_trace, version: "0.1.0"]
  def application, do: [mod: {CallbackTrace, []}]
end
