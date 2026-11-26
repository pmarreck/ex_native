defmodule ProjectHelper.MixProject do
  use Mix.Project
  def project do
    [app: :project_helper, version: "0.1.0",
     deps: [{:project_util, path: "../util"}]]
  end
end
