#!/usr/bin/env bash
# The existing project-source cases keep the original store path outside
# the compile directory. Compile the same module inside it as well.
set -euo pipefail
source "$1"
mode=$2
export MIX_ENV=dev HOME=$PWD
mkdir "${out:?}" local
cp "$3" local/kept.ex
file="$PWD/local/kept.ex"
if [[ $mode == oracle ]]; then
    elixirc -o beam "$file"
fi
for target in native actor; do
    if [[ $mode == oracle ]]; then
        elixir -pa beam -e 'FramePaths.run()' >"$out/$target"
    else
        exn emit-rust "$file" "--$target" --entry FramePaths.run/0 --out-dir "$target"
        build_independent_program "$target"
        env -i PATH=/unavailable "$target/target/debug/exnative-application" >"$out/$target"
    fi
done

# Mix compiles from the using application's root. ExNative is deliberately
# invoked from its parent. The provider is in a separate package.
mkdir -p client/lib client/deps/provider/lib client/deps/bridge/lib shared/lib
cat >client/mix.exs <<'EX'
defmodule Client.MixProject do
  use Mix.Project
  def project do
    [app: :client, version: "0.1.0",
     deps: [{:provider, path: "deps/provider"}, {:bridge, path: "deps/bridge"},
            {:shared, path: "../shared"}]]
  end
end
EX
cat >client/deps/bridge/mix.exs <<'EX'
defmodule Bridge.MixProject do
  use Mix.Project
  def project, do: [app: :bridge, version: "0.1.0", deps: [{:provider, path: "../provider"}]]
end
EX
cat >shared/mix.exs <<'EX'
defmodule Shared.MixProject do
  use Mix.Project
  def project, do: [app: :shared, version: "0.1.0"]
end
EX
cat >shared/lib/shared.ex <<'EX'
defmodule Shared do
  defmacro __using__(_) do
    quote location: :keep do
      def outside, do: raise "outside"
    end
  end
end
EX
cat >client/deps/bridge/lib/bridge.ex <<'EX'
defmodule Bridge do
  use Provider
  def run do
    try do
      supplied()
    rescue
      RuntimeError ->
        [{__MODULE__, :supplied, 0, info} | _] = __STACKTRACE__
        IO.inspect({:sibling, info[:file], info[:line]})
    end
  end
end
EX
cat >client/deps/provider/mix.exs <<'EX'
defmodule Provider.MixProject do
  use Mix.Project
  def project, do: [app: :provider, version: "0.1.0"]
end
EX
cat >client/deps/provider/lib/provider.ex <<'EX'
defmodule Provider do
  defmacro __using__(_) do
    quote location: :keep do
      def supplied do
        IO.inspect({:supplied, __ENV__.file})
        raise "provider"
      end
    end
  end
end
EX
cat >client/lib/client.ex <<'EX'
defmodule Client do
  use GenServer
  use Provider
  use Shared
  @impl true
  def init(value), do: {:ok, value}

  @file "lib/template.ex"
  def attributed do
    IO.inspect({:attributed, __ENV__.file})
    raise "template"
  end

  def run do
    IO.inspect({:ordinary, __ENV__.file})
    Bridge.run()
    try do
      outside()
    rescue
      RuntimeError ->
        [{__MODULE__, :outside, 0, info} | _] = __STACKTRACE__
        IO.inspect({:outside, info[:file], info[:line]})
    end

    try do
      supplied()
    rescue
      RuntimeError ->
        [{__MODULE__, :supplied, 0, info} | _] = __STACKTRACE__
        IO.inspect({:supplied, info[:file], info[:line]})
    end

    try do
      handle_call(:unhandled, {self(), make_ref()}, :ready)
    rescue
      RuntimeError ->
        [{__MODULE__, :handle_call, 3, info} | _] = __STACKTRACE__
        IO.inspect({:call, info[:file], info[:line]})
    end

    try do
      attributed()
    rescue
      RuntimeError ->
        [{__MODULE__, :attributed, 0, info} | _] = __STACKTRACE__
        IO.inspect({:attributed, info[:file], info[:line]})
    end
  end
end
EX
if [[ $mode == oracle ]]; then
    (cd client && mix compile)
fi
observe client actor Client.run mix

# Cross-package frames use project-relative paths in native executables
# under the source-path decision of December 27. Elixir retains absolute
# paths outside the compiling package. Assert each full line exactly once
# before comparing ordering and all other output.
if [[ $mode == oracle ]]; then
    sibling="$PWD/client/deps/provider/lib/provider.ex"
    outside="$PWD/shared/lib/shared.ex"
else
    sibling=deps/provider/lib/provider.ex
    outside=../shared/lib/shared.ex
fi
mv "$out/mix" trace
awk -v sibling="{:sibling, ~c\"$sibling\", 6}" -v outside="{:outside, ~c\"$outside\", 4}" '
    $0 == sibling { ++a; print "sibling frame"; next }
    $0 == outside { ++b; print "external frame"; next }
    { print }
    END { if (a != 1 || b != 1) exit 1 }
' trace >"$out/mix" || { cat trace >&2; exit 1; }
