defmodule Tools.MixProject do
  use Mix.Project
  def project, do: [app: :tools, version: "0.1.0"]
  def application, do: [extra_applications: [:ssl]]
end
