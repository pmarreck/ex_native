defmodule ErlangDep.MixProject do
  use Mix.Project
  def project do
    [app: :erlang_dep, version: "0.1.0", deps: [{:erl_helper, path: "packages/erl_helper"}]]
  end
end
