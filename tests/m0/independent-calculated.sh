# Compare the same local dependencies and imported build settings in both runtimes.
mkdir -p calculated/{lib,packages/{helper,extra,testing,hardware}/lib}
cat >calculated/mix.exs <<'EX'
defmodule Calculated.MixProject do
  use Mix.Project
  @version "0.1.0"
  def project, do: [app: :calculated, version: @version, elixir: requirement(), config_path: settings(), deps: deps()]
  defp settings, do: "settings/build.exs"
  defp requirement, do: if(Version.match?(@version, "~> 0.1"), do: "~> 1.20", else: "~> 99.0")
  def application, do: [env: [mode: mode(Mix.env()), target: Mix.target(), version: @version]]
  defp mode(:test), do: :testing
  defp mode(_), do: :development
  defp deps do
    [
      {:helper, path: "packages/helper", runtime: Mix.env() == :dev},
      {:extra, path: "packages/extra", optional: true, only: [:dev, :test], env: :test},
      {:testing, path: "packages/testing", only: :test, targets: :host},
      {:hardware, path: "packages/hardware", only: :test, targets: [:board, :sim]}
    ]
  end
end
EX
cat >calculated/packages/extra/mix.exs <<'EX'
defmodule Extra.MixProject do
  use Mix.Project
  def project, do: [app: :extra, version: "0.1.0", deps: [{:testing, path: "../testing", optional: true}]]
  def application, do: [env: [settings: {Mix.env(), Mix.target()}]]
end
EX
cat >calculated/packages/testing/mix.exs <<'EX'
defmodule Testing.MixProject do
  use Mix.Project
  def project, do: [app: :testing, version: "0.1.0"]
end
EX
cat >calculated/packages/hardware/mix.exs <<'EX'
defmodule Hardware.MixProject do
  use Mix.Project
  def project, do: [app: :hardware, version: "0.1.0"]
end
EX
cat >calculated/packages/helper/mix.exs <<'EX'
defmodule Helper.MixProject do
  use Mix.Project
  def project do
    [app: :helper, version: "0.1.0",
     deps: [{:missing, path: "../missing", only: [:test, :dev]},
            {:plugin, path: "../plugin", optional: true}]]
  end
  def application, do: [env: [settings: {Mix.env(), Mix.target()}]]
end
EX
cat >calculated/packages/helper/lib/helper.ex <<'EX'
defmodule Helper do
  def answer, do: 42
end
EX
mkdir -p calculated/settings/profiles
cat >calculated/settings/build.exs <<'EX'
import Config, warn: false
limit = if config_env() == :test, do: 5, else: 2
config :calculated, :options, [retry: [floor: 0, max: 10], location: %{"region" => :west}, note: nil]
profile = "profiles/#{config_env()}.exs"
app = if config_target() == :board, do: :helper, else: :calculated
if config_env() == :test do
  limit = 77
  import_config profile
  unless config_target() == :host do
    config app, branch: {:device, limit}
  else
    config app, :branch, {:host, limit}
  end
else
  import_config "profiles/dev.exs"
  config app, :branch, {:default, limit}
end
limit = limit + 7
key = :options
config :calculated, key, retry: [max: limit]
config :calculated, first: :main_first, second: :main_second
config :helper, first: :dep_first, second: :dep_second
target = :host
case {config_env(), config_target()} do
  {env, ^target} when env == :test ->
    config :calculated, :matched, {:guard, env}
  {:test, target} ->
    config :calculated, :matched, {:fallback, target}
  _ ->
    config :calculated, :matched, {:default, target}
end
cond do
  config_target() != target ->
    config :calculated, :selected, :device
  config_env() == :test ->
    config :calculated, :selected, :testing
  true ->
    config :calculated, :selected, :development
end
EX
cat >calculated/settings/profiles/dev.exs <<'EX'
import Config
limit = 99
config :calculated, :options, retry: [floor: 2, max: limit]
import_config "../#{config_target()}.exs"
EX
cat >calculated/settings/profiles/test.exs <<'EX'
import Config
limit = 99
config :calculated, :options, retry: [floor: 5, max: limit]
import_config "../#{config_target()}.exs"
EX
cat >calculated/settings/host.exs <<'EX'
import Config
config :calculated, :options, location: %{"region" => :east}
config :calculated, :built, {config_env(), :host}
EX
cat >calculated/settings/board.exs <<'EX'
import Config
config :calculated, :options, location: %{"region" => :east}
config :calculated, :built, {config_env(), :board}
EX
cat >calculated/settings/runtime.exs <<'EX'
import Config
board = config_target()
config :calculated, :startup, {config_env(), board}
EX
mkdir calculated/config
cat >calculated/config/config.exs <<'EX'
import Config
config :calculated, :built, :wrong_config
EX
cat >calculated/config/runtime.exs <<'EX'
import Config
config :calculated, :startup, :wrong_runtime
EX
cat >calculated/lib/main.ex <<'EX'
defmodule Calculated do
  def boot, do: IO.inspect(Application.ensure_all_started(:calculated))
  @built Application.compile_env!(:calculated, :built)
  @minimum Application.compile_env!(:calculated, [:options, :retry, :floor])
  @maximum Application.compile_env!(:calculated, [:options, :retry, :max])
  @region Application.compile_env!(:calculated, [:options, :location, "region"])
  @note Application.compile_env(:calculated, [:options, :note], :default)
  @missing Application.compile_env(:calculated, [:options, :note, :nested], :default)
  def main do
    IO.inspect({Application.fetch_env!(:calculated, :mode),
                Application.fetch_env!(:calculated, :target),
                Application.fetch_env!(:calculated, :version), Helper.answer()})
    IO.inspect({@minimum, @maximum, @region, @note, @missing})
    IO.inspect({@built, Application.fetch_env!(:calculated, :startup)})
    IO.inspect({Application.get_env(:calculated, :branch), Application.get_env(:helper, :branch)})
    IO.inspect({Application.fetch_env!(:calculated, :matched), Application.fetch_env!(:calculated, :selected)})
    IO.inspect(Application.spec(:calculated, :applications))
    IO.inspect(Application.spec(:calculated, :optional_applications))
    IO.inspect(Application.get_application(Helper))
    IO.inspect({Application.spec(:helper, :applications), Application.spec(:helper, :optional_applications)})
    IO.inspect({Application.fetch_env!(:helper, :settings), Application.fetch_env!(:extra, :settings)})
    app = if Application.fetch_env!(:calculated, :mode) == :testing, do: :helper, else: :calculated
    key = if Application.fetch_env!(:calculated, :target) == :host, do: :first, else: :second
    IO.inspect(Application.fetch_env!(app, key))
    IO.inspect({:returned, Application.fetch_env!(select_app(), select_key())})
  end
  defp select_app do
    IO.puts("select app")
    case Application.fetch_env!(:calculated, :mode) do
      :testing -> :helper
      _ -> :calculated
    end
  end
  defp select_key do
    IO.puts("select key")
    key(Application.fetch_env!(:calculated, :target))
  end
  defp key(:host), do: :first
  defp key(_), do: :second
end
EX
for profile in dev test test-board; do
  (
    export MIX_ENV=${profile%-board} MIX_TARGET=host
    if [[ $profile == test-board ]]; then export MIX_TARGET=board; fi
    if [[ $mode == oracle ]]; then (cd calculated && mix compile); fi
    observe calculated actor Calculated.boot "startup-$profile"
    case "$profile" in
      dev) startup="[:helper, :extra, :calculated]" ;;
      test) startup="[:testing, :extra, :calculated]" ;;
      test-board) startup="[:extra, :hardware, :calculated]" ;;
    esac
    grep -Fx "{:ok, $startup}" "$out/startup-$profile"
    for target in native actor; do
      name="calculated-$profile-$target"
      observe calculated "$target" Calculated.main "$name"
      grep -Fx "{{:$MIX_ENV, :$MIX_TARGET}, {:$MIX_ENV, :$MIX_TARGET}}" "$out/$name"
      case "$profile" in
        dev) branch="{{:default, 2}, nil}" ;;
        test) branch="{{:host, 77}, nil}" ;;
        test-board) branch="{nil, {:device, 77}}" ;;
      esac
      grep -Fx "$branch" "$out/$name"
      case "$profile" in
        dev) selected='{{:default, :host}, :development}' ;;
        test) selected='{{:guard, :test}, :testing}' ;;
        test-board) selected='{{:fallback, :board}, :device}' ;;
      esac
      grep -Fx "$selected" "$out/$name"
      grep -Fx "{{:prod, :$MIX_TARGET}, {:test, :$MIX_TARGET}}" "$out/$name"
      case "$profile" in
        dev) suffix='' ;;
        test) suffix=', :testing' ;;
        test-board) suffix=', :hardware' ;;
      esac
      prefix=''
      if [[ $profile == dev ]]; then prefix=', :helper'; fi
      grep -Fx "{[:kernel, :stdlib, :elixir, :plugin], [:plugin]}" "$out/$name"
      grep -Fx "[:kernel, :stdlib, :elixir$prefix, :extra$suffix]" "$out/$name"
      grep -Fx "[:extra]" "$out/$name"
      grep -Fx ":helper" "$out/$name"
      case "$profile" in
        dev) result=:main_first ;;
        test) result=:dep_first ;;
        test-board) result=:dep_second ;;
      esac
      grep -Fx "$result" "$out/$name"
      printf "select app\nselect key\n{:returned, %s}\n" "$result" | diff -u - <(tail -n3 "$out/$name")
      test "$(grep -c "^select " "$out/$name")" = 2
      if [[ $MIX_ENV == test ]]; then
        grep -Fx '{:testing, :'"$MIX_TARGET"', "0.1.0", 42}' "$out/$name"
        grep -Fx '{5, 12, :east, nil, :default}' "$out/$name"
      else
        grep -Fx '{:development, :host, "0.1.0", 42}' "$out/$name"
        grep -Fx '{2, 9, :east, nil, :default}' "$out/$name"
      fi
    done
  )
done
