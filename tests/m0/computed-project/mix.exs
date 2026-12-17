defmodule NativeProject.MixProject do
  use Mix.Project
  @version "0.1.0"
  def project do
    [app: :native_project, version: @version,
     elixirc_paths: paths(Mix.env()), deps: deps()]
  end
  defp paths(:test), do: ["test-source"]
  defp paths(_), do: ["source"]
  defp deps, do: [{:project_helper, path: "packages/helper"}]
end
