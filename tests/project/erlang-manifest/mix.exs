defmodule NativeManifest.MixProject do
  use Mix.Project
  def project, do: [app: :native_manifest, version: "0.1.0", erlc_paths: ["src"]]
end
