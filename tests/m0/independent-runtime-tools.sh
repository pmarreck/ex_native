#!/usr/bin/env bash
set -euo pipefail
source "$2"
setup runtime-logger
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

# Keep the production branch and the runtime overrides in one executable.
mkdir -p endpoint/config endpoint/lib
cat >endpoint/mix.exs <<'EX'
defmodule Web.MixProject do
  use Mix.Project
  def project, do: [app: :web, version: "0.1.0"]
end
EX
cat >endpoint/config/config.exs <<'EX'
import Config
config :web, Web.Endpoint,
  url: [host: "localhost"],
  adapter: Web.Adapter,
  render_errors: [formats: [html: Web.HTML, json: Web.JSON], layout: false],
  pubsub_server: Web.PubSub,
  live_view: [signing_salt: "fixture"]
config :web, Web.Repo, pool_size: 2, socket_options: []
EX
cat >endpoint/config/runtime.exs <<'EX'
import Config
if System.get_env("PHX_SERVER") do
  config :web, Web.Endpoint, server: true
end
config :web, Web.Endpoint, http: [port: String.to_integer(System.get_env("PORT", "4000"))]
if config_env() == :prod do
  host = System.get_env("PHX_HOST") || "example.com"
  config :web, Web.Endpoint,
    url: [host: host, port: 443, scheme: "https"],
    http: [ip: {0, 0, 0, 0, 0, 0, 0, 0}],
    check_origin: false,
    secret_key_base: System.get_env("SECRET_KEY_BASE", "fixture")
  sockets = if System.get_env("ECTO_IPV6") in ~w(true 1), do: [:inet6], else: []
  config :web, Web.Repo, url: System.get_env("DATABASE_URL"), pool_size: 10, socket_options: sockets
end
config :web, :opts, format: "f", metadata: [:request_id]
config :web, :opts, metadata: [:other], z: 3
config :web, :provider, format: "f", metadata: [:request_id], mod: Web.B
EX
cat >endpoint/lib/web.ex <<'EX'
defmodule Web do
  def main do
    o = Application.fetch_env!(:web, Web.Endpoint)
    IO.inspect(o[:url])
    IO.inspect(o[:http])
    IO.inspect(o[:server])
    false = o[:check_origin]
    IO.inspect(o[:secret_key_base] == "fixture")
    repo = Application.fetch_env!(:web, Web.Repo)
    10 = repo[:pool_size]
    IO.inspect(repo[:socket_options])
    IO.inspect(Application.get_env(:web, :opts, []))
    options = Application.get_env(:web, :provider, [])
    "f" = options[:format]
    [:request_id] = options[:metadata]
    provider = Application.fetch_env!(:web, :provider)[:mod]
    provider.run()
  end
end
defmodule Web.B do
  def run, do: IO.puts("B")
end
EX
MIX_ENV=prod EXN_ALLOW_MISSING_ELSE=1 exn emit-rust endpoint --actor --entry Web.main/0 --out-dir web
build_independent_program web
for scenario in default configured; do
  host=example.com port=4000 server=nil original=true sockets='[]' overrides=()
  if [[ $scenario == configured ]]; then
    host=app.example.com port=5000 server=true original=false sockets='[:inet6]'
    overrides=(PHX_SERVER=1 PHX_HOST="$host" PORT="$port" SECRET_KEY_BASE=changed ECTO_IPV6=1)
  fi
  env -i PATH=/unavailable EXN_WORKER_THREADS=1 "${overrides[@]}" web/target/debug/exnative-application >actual 2>stderr || {
    cat actual stderr >&2
    exit 1
  }
  test ! -s stderr
  printf '[host: "%s", port: 443, scheme: "https"]\n[port: %s, ip: {0, 0, 0, 0, 0, 0, 0, 0}]\n' "$host" "$port" >expected
  printf '%s\n' "$server" "$original" "$sockets" '[format: "f", metadata: [:other], z: 3]' B >>expected
  diff -u expected actual
done

# A startup write can introduce a heterogeneous keyword list or replace
# part of an existing one. Compare actual handler output in both cases.
mkdir -p formatter/lib formatter/config
cat >formatter/mix.exs <<'EX'
defmodule Tools.MixProject do
  use Mix.Project
  def project, do: [app: :tools, version: "0.1.0"]
  def application, do: [extra_applications: [:logger]]
end
EX
cat >formatter/lib/tool.ex <<'EX'
defmodule Tools do
  require Logger
  def main do
    {:ok, _} = Application.ensure_all_started(:tools)
    IO.inspect(Logger.level())
    Logger.info("info one")
    Logger.warning("warn one")
    Logger.error("error one", request_id: "r1")
    :logger.info("erl info")
    Logger.flush()
  end
end
EX
cat >formatter/config/runtime.exs <<'EX'
import Config
config :logger, :default_formatter, format: "[$level] $message $metadata\n", metadata: [:request_id]
EX
printf '%s\n' ':debug' '[info] info one ' '[warning] warn one ' \
  '[error] error one request_id=r1 ' '[info] erl info ' >expected
for kind in fresh overriding; do
  if [[ $kind == overriding ]]; then
    cat >formatter/config/config.exs <<'EX'
import Config
config :logger, :default_formatter, format: "a $message\n"
EX
  fi
  exn emit-rust formatter --actor --entry Tools.main/0 --out-dir "$kind"
  build_independent_program "$kind"
  env -i PATH=/unavailable EXN_WORKER_THREADS=1 "$kind/target/debug/exnative-application" >actual 2>stderr || {
    cat actual stderr >&2
    exit 1
  }
  test ! -s stderr
  diff -u expected actual
done

# The legacy console setting supplies the formatter only when no modern
# formatter was configured. Logger tags are separate from Erlang metadata.
mkdir -p metadata/lib metadata/config
cp formatter/mix.exs metadata/
cat >metadata/lib/gen.ex <<'EX'
defmodule Tools.Gen do
  defmacro __using__(_) do
    quote location: :keep do
      require Logger
      def generated do
        Logger.info("kept")
      end
    end
  end
end
EX
cat >metadata/lib/tool.ex <<'EX'
defmodule Tools do
  use Tools.Gen
  require Logger
  def main do
    {:ok, _} = Application.ensure_all_started(:tools)
    settings = Application.fetch_env!(:logger, :default_formatter)
    false = Keyword.has_key?(settings, :level)
    true = Keyword.has_key?(settings, :format)
    Logger.debug("hidden by console level")
    generated()
    Logger.info("plain")
    Logger.info("nil", domain: nil)
    Logger.info("atom", domain: :request)
    Logger.info("explicit", domain: [:request], application: :mine)
    Logger.info("file", domain: [:request], file: "manual")
    Logger.info(fn -> {"lazy", domain: [:inner]} end, domain: [:request])
    :ok = Logger.put_module_level(Tools, :error)
    Logger.info("hidden by module level")
    Logger.bare_log(:info, evaluated())
    true = Process.get(:evaluated)
    :ok = Logger.delete_module_level(Tools)
    Logger.metadata(domain: [:background], file: "process", application: :x)
    Logger.info("process")
    :logger.info("erl")
    Logger.flush()
  end
  defp evaluated do
    Process.put(:evaluated, true)
    "bare"
  end
end
EX
cat >metadata/config/runtime.exs <<'EX'
import Config
config :logger, :console, level: :info, format: "x $message\n"
EX
for kind in legacy modern; do
  if [[ $kind == legacy ]]; then
    printf 'x %s\n' kept plain nil atom explicit file lazy bare process erl >expected
  else
    cat >metadata/config/runtime.exs <<'EX'
import Config
config :logger, :console, level: :info, format: "x $message\n"
config :logger, :default_formatter,
  format: "$message $metadata\n", metadata: [:file, :domain, :application]
EX
    printf '%s \n' 'kept file=lib/gen.ex domain=elixir application=tools' \
      'plain file=lib/tool.ex domain=elixir application=tools' \
      'nil file=lib/tool.ex domain=elixir application=tools' \
      'atom file=lib/tool.ex domain=elixir application=tools' \
      'explicit file=lib/tool.ex domain=elixir.request application=mine' \
      'file file=manual domain=elixir.request application=tools' \
      'lazy file=lib/tool.ex domain=elixir.inner application=tools' \
      'bare domain=elixir' 'process file=process domain=elixir application=tools' \
      'erl file=process domain=background application=x' >expected
  fi
  exn emit-rust metadata --actor --entry Tools.main/0 --out-dir "$kind"
  build_independent_program "$kind"
  env -i PATH=/unavailable EXN_WORKER_THREADS=1 "$kind/target/debug/exnative-application" >actual 2>stderr || {
    cat actual stderr >&2
    exit 1
  }
  test ! -s stderr
  diff -u expected actual
done

# The deprecated level is accepted by the Elixir API only. The macro
# still skips its message and metadata when a module filter blocks it.
mkdir -p alias-level/lib alias-level/config
cp formatter/mix.exs alias-level/
cat >alias-level/config/runtime.exs <<'EX'
import Config
config :logger, level: :warn
config :logger, :default_formatter, format: "$level $message\n"
EX
cat >alias-level/lib/tool.ex <<'EX'
defmodule Tools do
  require Logger

  def main do
    {:ok, _} = Application.ensure_all_started(:tools)
    :warning = Logger.level()
    :warn = Application.get_env(:logger, :level)
    {:error, {:invalid_level, :warn}} = Logger.put_module_level(Tools, :warn)
    :ok = Logger.put_process_level(self(), :warn)
    :warning = Logger.get_process_level(self())
    :ok = Logger.put_process_level(self(), :error)
    Logger.warning("hidden by process level")
    :ok = Logger.delete_process_level(self())
    nil = Logger.get_process_level(self())
    :eq = Logger.compare_levels(:warning, :warn)
    :lt = Logger.compare_levels(:warn, :error)
    :ok = Logger.put_module_level(Tools, :error)
    Logger.log(:warn, evaluated(), hidden: evaluated())
    nil = Process.get(:evaluated)
    Logger.bare_log(:warn, "bare")
    :ok = Logger.delete_module_level(Tools)
    Logger.log(level(), "alias")
    1 = Process.get(:checked)
    Logger.log(:warning, "current")
    Logger.flush()
  end

  defp evaluated do
    Process.put(:evaluated, true)
    "hidden"
  end

  defp level do
    Process.put(:checked, Process.get(:checked, 0) + 1)
    :warn
  end
end
EX
printf '%s\n' 'warning bare' 'warning alias' 'warning current' >expected
{
  printf '%s\n\n' 'warning: :logger :level has been set to :warn in config files, please use :warning instead'
  for n in 1 2 3 4 5 6; do
    printf '%s\n\n' 'warning: the log level :warn is deprecated, use :warning instead'
  done
} >expected-err
exn emit-rust alias-level --actor --entry Tools.main/0 --out-dir alias-out
build_independent_program alias-out
env -i PATH=/unavailable EXN_WORKER_THREADS=1 alias-out/target/debug/exnative-application >actual 2>stderr || {
  cat actual stderr >&2
  exit 1
}
diff -u expected actual
diff -u expected-err stderr

# A handler level, unlike the primary level, goes to Erlang unchanged.
cat >alias-level/config/runtime.exs <<'EX'
import Config
config :logger, :console, level: :warn
EX
cat >alias-level/lib/tool.ex <<'EX'
defmodule Tools do
  require Logger

  def main do
    {:ok, _} = Application.ensure_all_started(:tools)
    :debug = Logger.level()
    Logger.warning("no handler")
    Logger.flush()
  end
end
EX
exn emit-rust alias-level --actor --entry Tools.main/0 --out-dir alias-handler
build_independent_program alias-handler
env -i PATH=/unavailable EXN_WORKER_THREADS=1 alias-handler/target/debug/exnative-application >actual 2>stderr
test ! -s actual
printf '%s\n' 'Could not attach default Logger handler: {:invalid_level, :warn}' >expected-err
diff -u expected-err stderr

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
# Measure startup alone as well as the default GenServer report. The
# format parser's recursive list walks once dominated compilation here.
run 0 exn check logger --actor --entry Tools.logger_start/0
run 0 exn check logger --actor --entry Tools.logger/0
# Starting runtime_tools adds an application write. This activates a
# second configuration analysis pass with its own recursive summaries.
sed -i 's/\[:logger\]/[:logger, :runtime_tools]/' logger/mix.exs
run 0 exn emit-rust logger --actor --entry Tools.logger_with_tools/0 --out-dir logged
build_independent_program logged
printf '%s\n' '' '[error] Tools.Server PID received unexpected message in handle_info/2: :unexpected' '' \
  'day=2026-01-01 time_of_day=12:34:56.123 local=2026-02-03 04:05:06 utc=2026-03-04 05:06:07Z done' >expected
for workers in 1 4; do
  env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" logged/target/debug/exnative-application >actual 2>stderr
  test ! -s stderr
  sed -E 's/^[0-9]{2}:[0-9]{2}:[0-9]{2}\.[0-9]{3} //;s/#PID<[0-9]+\.[0-9]+\.[0-9]+>/PID/' actual >normalized
  diff -u expected normalized
done

mkdir -p resources/lib resources/config resources/support/lib
cp "$1" resources/lib/tools.ex
cat >resources/config/runtime.exs <<'EX'
import Config
config :resources, :opts, format: "f", metadata: [:request_id]
EX
cat >resources/support/mix.exs <<'EX'
defmodule Support.MixProject do
  use Mix.Project
  def project, do: [app: :support, version: "0.1.0"]
end
EX
cat >resources/mix.exs <<'EX'
defmodule Resources.MixProject do
  use Mix.Project
  def project, do: [app: :resources, version: "0.1.0", deps: [{:support, path: "support"}]]
  def application, do: [extra_applications: [:public_key, {:eex, :optional}, :eex,
    xmerl: :optional, unused_optional: :optional, support: :optional]]
end
EX
exn emit-rust resources --actor --entry Tools.resources/0 --out-dir bundled
build_independent_program bundled
env -i PATH=/unavailable EXN_WORKER_THREADS=1 bundled/target/debug/exnative-application >actual 2>stderr || {
  cat actual stderr >&2
  exit 1
}
test ! -s stderr
printf '%s\n' '[:asn1, :crypto, :public_key, :eex, :xmerl, :support, :resources]' >expected
diff -u expected actual
