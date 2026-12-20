defmodule NativeProject.MixProject do
  use Mix.Project
  @product :native_project
  @version "0.1.0"
  @source_root "source"
  @helper_path "packages/helper"
  @extra_apps []
  def project do
    [app: @product, version: @version,
     elixirc_paths: paths(Mix.env()), deps: deps()]
  end
  def application, do: [extra_applications: @extra_apps]
  defp paths(:test), do: ["test-source"]
  defp paths(_), do: [@source_root]
  defp deps, do: [{:project_helper, path: @helper_path}]
end
