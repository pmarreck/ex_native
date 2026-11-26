defmodule NativeProject.MixProject do
  use Mix.Project
  def project do
    [app: :native_project, version: "0.1.0",
     deps: [{:project_helper, path: "packages/helper"}]]
  end
end
