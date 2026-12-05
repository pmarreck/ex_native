defmodule NativeEnv.MixProject do
  use Mix.Project

  def project do
    [app: :native_env, version: "0.1.0", deps: [{:env_helper, path: "packages/env_helper"}]]
  end

  def application do
    [included_applications: [:env_helper]]
  end
end
