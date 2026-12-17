# Resolve the same choices at boot in each VM-free executable and in
# pinned Mix. The label has the same atom identity as a possible module.
mkdir -p routing/{lib,config}
cat >routing/mix.exs <<'EX'
defmodule Router.MixProject do
  use Mix.Project
  def project, do: [app: :routing, version: "0.1.0"]
end
EX
cat >routing/config/config.exs <<'EX'
import Config
config :routing, :route, handler: Router.Left, label: Router.Left
config :routing, :routes, left: Router.Left, right: Router.Right, label: Router.Missing
config :routing, left: Router.Left, right: Router.Right
config :routing, :optional, Router.Left
config :routing, :metadata, tag: :initial, keep: :kept
config :routing, :live, Router.Left
config :routing, :paths, handler: Router.Left, label: Router.Missing
EX
cat >routing/config/runtime.exs <<'EX'
import Config
left = Router.Left
right = Router.Right
unless System.get_env("EXN_ROUTE") == "right" do
  config :routing, :route, handler: left
  config :routing, :selected, :left
else
  config :routing, :selected, :right
  config :routing, :route, handler: right
end
config :routing, :metadata, tag: :staged
config :routing,
  if((IO.puts("key"); System.get_env("EXN_ROUTE") == "right"), do: :live, else: :note),
  if(IO.puts("value") == :ok, do: right, else: left)
field = if System.get_env("EXN_ROUTE") == "right", do: :handler, else: :label
config :routing, :paths, Keyword.put([], field, right)
if System.get_env("EXN_ROUTE") == "right" do
  config :routing, :optional, right
  config :routing, :metadata, tag: :updated
else
  config :routing, :only_left, nil
end
EX
cat >routing/lib/router.ex <<'EX'
defmodule Router.Left do
  def run, do: "left"
end
defmodule Router.Right do
  def run, do: "right"
end
defmodule Router do
  def main do
    options = Application.fetch_env!(:routing, :route)
    IO.inspect(Application.fetch_env!(:routing, :selected))
    IO.inspect(Keyword.get(options, :label) == Router.Left)
    IO.puts(apply(Keyword.get(options, :handler), :run, []))
    routes = Application.fetch_env!(:routing, :routes)
    key = if System.get_env("EXN_ROUTE") == "right", do: :right, else: :left
    IO.inspect(read(routes, :label) == Router.Missing)
    IO.puts(apply(read(routes, key), :run, []))
    IO.puts(apply(Application.fetch_env!(:routing, :optional), :run, []))
    IO.inspect(Application.get_env(:routing, :only_left, :absent))
    metadata = Application.fetch_env!(:routing, :metadata)
    IO.inspect({Keyword.get(metadata, :tag), Keyword.get(metadata, :keep)})
    IO.puts(apply(Application.fetch_env!(:routing, :live), :run, []))
    paths = Application.fetch_env!(:routing, :paths)
    IO.puts(apply(Keyword.get(paths, :handler), :run, []))
    IO.inspect(Keyword.get(paths, :label) == Router.Right)
    IO.puts(apply(Application.fetch_env!(:routing, key), :run, []))
    IO.inspect(Application.fetch_env(:routing, key))
    IO.inspect(:application.get_env(:routing, key))
    result = Application.get_env(:routing,
      if((IO.puts("read key"); key == :right), do: :right, else: :missing),
      (IO.puts("read default"); :fallback))
    IO.inspect(result)
    {:ok, receiver} = Application.fetch_env(:routing, key)
    IO.puts(apply(receiver, :run, []))
    app = if key == :right, do: :routing, else: :absent_app
    IO.inspect(Keyword.get(Application.get_all_env(app), :selected, :absent))
    IO.inspect(Keyword.get(:application.get_all_env(app), :selected, :absent))
    report(app, key)
  end

  defp report(app, key) do
    IO.inspect(Keyword.get(Application.get_all_env(app), :selected, :absent))
    IO.inspect(Keyword.get(:application.get_all_env(app), :selected, :absent))
    pair(key, :routing)
  end

  defp pair(key, app) do
    IO.inspect(Application.fetch_env(app, key))
    IO.inspect(:application.get_env(app, key))
    IO.inspect(Application.get_env(app, key))
    IO.inspect(:application.get_env(app, key, (IO.puts("eager"); :unused)))
    IO.puts(apply(Application.fetch_env!(app, key), :run, []))
  end

  defp read(options, key) do
    Keyword.get(options, key)
  end
end
EX
if [[ $mode == oracle ]]; then
  (cd routing && mix compile)
fi
for target in native actor; do
  if [[ $mode == rust ]]; then
    exn emit-rust routing "--$target" --entry Router.main/0 --out-dir "routing-$target"
    cargo build --manifest-path "routing-$target/Cargo.toml" --offline --frozen
  fi
  for route in left right; do
    actual=$out/route-$target-$route
    if [[ $mode == oracle ]]; then
      (cd routing && EXN_ROUTE=$route mix run --no-start --no-compile -e 'Router.main()') >"$actual"
    else
      env -i PATH=/unavailable EXN_ROUTE="$route" "routing-$target/target/debug/exnative-application" >"$actual"
    fi
    {
      printf 'key\nvalue\n'
      printf ':%s\ntrue\n%s\ntrue\n%s\n%s\n' "$route" "$route" "$route" "$route"
      if [[ $route == right ]]; then
        printf ':absent\n{:updated, :kept}\n'
        printf 'right\nright\nfalse\n'
      else
        printf 'nil\n{:staged, :kept}\n'
        printf 'left\nleft\ntrue\n'
      fi
      printf '%s\n' "$route"
      printf '{:ok, Router.%s}\n' "${route^}" "${route^}"
      printf 'read key\nread default\n'
      if [[ $route == right ]]; then
        printf 'Router.Right\n'
        printf 'right\n:right\n:right\n'
      else
        printf ':fallback\n'
        printf 'left\n:absent\n:absent\n'
      fi
      if [[ $route == right ]]; then
        printf ':right\n:right\n'
      else
        printf ':absent\n:absent\n'
      fi
      printf '{:ok, Router.%s}\n' "${route^}" "${route^}"
      printf 'Router.%s\neager\nRouter.%s\n%s\n' "${route^}" "${route^}" "$route"
    } | diff -u - "$actual"
  done
done
