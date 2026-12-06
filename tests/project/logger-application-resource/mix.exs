defmodule NativeLoggerResource.MixProject do
  use Mix.Project

  def project, do: [app: :native_logger_resource, version: "0.1.0"]
  def application, do: [extra_applications: [:logger]]
end
