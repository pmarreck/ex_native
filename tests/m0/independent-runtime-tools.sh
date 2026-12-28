#!/usr/bin/env bash
set -euo pipefail
mkdir -p tools/lib tools/config resume
cat >tools/mix.exs <<'EX'
defmodule Tools.MixProject do
  use Mix.Project
  def project, do: [app: :tools, version: "0.1.0"]
  def application, do: [extra_applications: [:runtime_tools]]
end
EX
cp "$1" tools/lib/tool.ex
exn emit-rust tools --actor --entry Tools.main/0 --out-dir actor
jq -e '.functions | has("ttb_autostart.start_link/0") and has("ttb_autostart.handle_info/2")' \
  actor/reachability.json
build_independent_program actor
exe=$PWD/actor/target/debug/exnative-application
printf '%s\n' '[:runtime_tools, :tools]' stopped >expected
for workers in 1 4; do
  env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" "$exe" >actual 2>stderr
  test ! -s stderr
  diff -u expected actual
done

# A native program cannot resume a VM trace. Never consume or remove it.
printf 'trace data\0\001' >saved
cp saved resume/ttb_autostart.bin
(cd resume && env -i PATH=/unavailable EXN_WORKER_THREADS=1 "$exe") >actual 2>stderr
test ! -s stderr
printf '%s\n' '{:unsupported_trace_resume, {:runtime_tools, :start, [:normal, []]}}' >expected
diff -u expected actual
cmp saved resume/ttb_autostart.bin

cat >tools/config/config.exs <<'EX'
import Config
config :runtime_tools, :ttb_autostart_module, :custom_provider
EX
exn emit-rust tools --actor --entry Tools.custom/0 --out-dir custom
build_independent_program custom
env -i PATH=/unavailable EXN_WORKER_THREADS=1 custom/target/debug/exnative-application >actual 2>stderr
test ! -s stderr
printf '%s\n' '{:unsupported_trace_module, {:runtime_tools, :start, [:normal, []]}}' >expected
diff -u expected actual

# Bundled applications lack a Mix project path. Their runtime settings
# must still override both compiled configuration and resource defaults.
cat >tools/mix.exs <<'EX'
defmodule Tools.MixProject do
  use Mix.Project
  def project, do: [app: :tools, version: "0.1.0"]
  def application, do: [included_applications: [:runtime_tools, :logger]]
end
EX
cat >tools/config/runtime.exs <<'EX'
import Config
config :runtime_tools, :ttb_autostart_module, :runtime_provider
config :logger, truncate: 77, mine: 5
config :kernel, mine: 5
config :stdlib, mine: 6
EX
exn emit-rust tools --actor --entry Tools.runtime/0 --out-dir runtime
build_independent_program runtime
env -i PATH=/unavailable EXN_WORKER_THREADS=1 runtime/target/debug/exnative-application >actual 2>stderr
test ! -s stderr
diff -u expected actual

# The default GenServer.handle_info/2 uses map-valued error metadata.
mkdir -p logger/lib logger/config
cp "$1" logger/lib/tools.ex
# As in independent-server.ex, compare the caller's expansion separately
# from the independently implemented OTP callback bodies. Run the default
# implementation here, including its error report and message ordering.
cat >logger/lib/server.ex <<'EX'
defmodule Tools.Server do
  use GenServer
  @impl true
  def init(value), do: {:ok, value}
  @impl true
  def handle_call(:barrier, _from, state), do: {:reply, :ok, state}
end
EX
cat >logger/mix.exs <<'EX'
defmodule Tools.MixProject do
  use Mix.Project
  def project, do: [app: :tools, version: "0.1.0"]
  def application, do: [extra_applications: [:logger]]
end
EX
cat >logger/config/runtime.exs <<'EX'
import Config
config :logger, level: :error
EX
exn emit-rust logger --actor --entry Tools.logger/0 --out-dir logged
build_independent_program logged
printf '%s\n' '' '[error] Tools.Server PID received unexpected message in handle_info/2: :unexpected' '' \
  'day=2026-01-01 time_of_day=12:34:56.123 local=2026-02-03 04:05:06 utc=2026-03-04 05:06:07Z done' >expected
for workers in 1 4; do
  env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" logged/target/debug/exnative-application >actual 2>stderr
  test ! -s stderr
  sed -E 's/^[0-9]{2}:[0-9]{2}:[0-9]{2}\.[0-9]{3} //;s/#PID<[0-9]+\.[0-9]+\.[0-9]+>/PID/' actual >normalized
  diff -u expected normalized
done

mkdir -p resources/lib
cp "$1" resources/lib/tools.ex
cat >resources/mix.exs <<'EX'
defmodule Resources.MixProject do
  use Mix.Project
  def project, do: [app: :resources, version: "0.1.0"]
  def application, do: [extra_applications: [:public_key, {:eex, :optional}, :eex, xmerl: :optional, unused_optional: :optional]]
end
EX
exn emit-rust resources --actor --entry Tools.resources/0 --out-dir bundled
build_independent_program bundled
env -i PATH=/unavailable EXN_WORKER_THREADS=1 bundled/target/debug/exnative-application >actual 2>stderr || {
  cat actual stderr >&2
  exit 1
}
test ! -s stderr
printf '%s\n' '[:asn1, :crypto, :public_key, :eex, :xmerl, :resources]' >expected
diff -u expected actual
