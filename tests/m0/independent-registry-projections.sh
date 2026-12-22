# Every atom field can supply the receiver when the key is unrestricted.
mkdir -p all-fields/{config,lib}
cp subscribers/mix.exs all-fields/
cat >all-fields/config/config.exs <<'EX'
import Config
config :subscribers, options: %{handler: Subscribers.Events, other: Subscribers.Other}
EX
cat >all-fields/lib/subscribers.ex <<'EX'
defmodule Subscribers.Other do
  def record([{pid, value}], label), do: IO.inspect({:other, pid == self(), value, label})
end
defmodule Subscribers.Events do
  def record([{pid, value}], label), do: IO.inspect({:events, pid == self(), value, label})
end
defmodule Subscribers do
  def setup do
    name = :event_callbacks
    {:ok, _} = Registry.start_link(keys: :unique, name: name)
    {:ok, _} = Registry.register(name, :event, 42)
    name
  end
  def all do
    name = setup()
    field = String.to_atom(System.get_env("KEY", "handler"))
    opts = Application.fetch_env!(:subscribers, :options)
    Registry.dispatch(name, :event, {Map.fetch!(opts, field), :record, [:all]})
  end
  def default do
    name = setup()
    field = String.to_atom(System.get_env("KEY", "handler"))
    opts = Application.fetch_env!(:subscribers, :options)
    Registry.dispatch(name, :event, {Map.get(opts, field, Subscribers.Events), :record, [:default]})
  end
  def replace do
    name = setup()
    field = String.to_atom(System.get_env("KEY", "handler"))
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other))
    Registry.dispatch(name, :event, {Map.fetch!(Application.fetch_env!(:subscribers, :options), field), :record, [:replace]})
  end
  def insert do
    name = setup()
    field = String.to_atom(System.get_env("KEY", "handler"))
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, Map.put(opts, :later, Missing.Written))
    Registry.dispatch(name, :event, {Map.fetch!(Application.fetch_env!(:subscribers, :options), field), :record, [:insert]})
  end
end
EX
cp -r all-fields broken-fields
sed -i 's/handler: Subscribers.Events/handler: Missing.Receiver/' broken-fields/config/config.exs

for entry in all default replace; do
  project=all-fields
  keys=(handler other)
  case "$entry" in
    all) roles='[[2,42,"Elixir.Subscribers.Events"],[2,69,"Elixir.Subscribers.Other"]]' ;;
    default)
      keys+=(absent)
      roles='[[2,42,"Elixir.Subscribers.Events"],[2,69,"Elixir.Subscribers.Other"],[24,59,"Elixir.Subscribers.Events"]]' ;;
    replace)
      project=broken-fields
      roles='[[2,67,"Elixir.Subscribers.Other"],[30,73,"Elixir.Subscribers.Other"]]' ;;
  esac
  pkg=registry-any-$entry
  exn emit-rust "$project" --actor --entry "Subscribers.$entry/0" --out-dir "$pkg"
  jq -e --argjson roles "$roles" '
    ([.[] | select(.config_receiver or .receiver_argument) |
      [.line,.column,.atom]] | sort) == $roles
  ' "$pkg/source-aliases.json"
  build_independent_program "$pkg"
  for key in "${keys[@]}"; do
    if test "$key" = other || test "$entry" = replace; then tag=other; else tag=events; fi
    echo "{:$tag, true, 42, :$entry}" >expected
    for workers in 1 2 4; do
      env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" KEY="$key" \
        "$pkg/target/debug/exnative-application" >actual 2>stderr
      test ! -s stderr
      diff -u expected actual
    done
  done
done

for entry in all default insert; do
  if test "$entry" = insert; then
    project=all-fields
    field=later
    missing=Missing.Written
  else
    project=broken-fields
    field=handler
    missing=Missing.Receiver
  fi
  sed "s/MyApp.Handler/$missing/g;s/:my_app, :handler)/:subscribers, :options, key path [:$field])/" \
    expected-config-error >expected
  if exn check "$project" --actor --entry "Subscribers.$entry/0" --diagnostics json >stdout 2>stderr; then
    echo "accepted $missing in $entry" >&2
    exit 1
  fi
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  diff -u expected actual
done

source "$(dirname "${BASH_SOURCE[0]}")/independent-closure-receivers.sh"
