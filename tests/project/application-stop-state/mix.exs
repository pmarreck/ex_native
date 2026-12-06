defmodule NativeStopContract.MixProject do
  use Mix.Project
  def project, do: [app: :native_stop_contract, version: "0.1.0"]
  def application, do: [mod: {NativeStopContract.App, :initial}]
end
