# A closure can carry a snapshot across a write. Only the value used as
# a receiver is a module reference, including when another closure reads
# a sibling key to pass as ordinary data in the very same call.
mkdir -p capture-config/{config,lib};cat >capture-config/mix.exs <<'EX'
defmodule Subscribers.MixProject do
  use Mix.Project
  def project, do: [app: :subscribers, version: "0.1.0"]
end
EX
cat >capture-config/config/config.exs <<'EX'
import Config
config :subscribers, options: %{handler: Subscribers.Events, other: Subscribers.Other}
EX
cat >capture-config/lib/subscribers.ex <<'EX'
defmodule Subscribers.Other do
  def record(label), do: IO.inspect({:other, label})
end
defmodule Subscribers.Events do
  def record(label), do: IO.inspect({:events, label})
end
defmodule Subscribers do
  def simple do
    opts = Application.fetch_env!(:subscribers, :options)
    cb = fn -> Map.fetch!(opts, :handler) end
    apply(cb.(), :record, [:simple])
  end
  def saved do
    opts = Application.fetch_env!(:subscribers, :options)
    cb = fn -> Map.fetch!(opts, :handler) end
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other))
    apply(cb.(), :record, [:saved])
  end
  def captured do
    opts = Application.fetch_env!(:subscribers, :options)
    current = Map.fetch!(opts, :handler)
    cb = fn -> current end
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other))
    apply(cb.(), :record, [:captured])
  end
  def arg do
    opts = Application.fetch_env!(:subscribers, :options)
    cb = fn map -> Map.fetch!(map, :handler) end
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other))
    apply(cb.(opts), :record, [:arg])
  end
  def data do
    opts = Application.fetch_env!(:subscribers, :options)
    cb = fn -> Map.fetch!(opts, :handler) end
    IO.inspect(cb.())
  end
  def separate do
    opts = Application.fetch_env!(:subscribers, :options)
    ignored = fn -> Map.fetch!(opts, :other) end
    selected = fn -> Map.fetch!(opts, :handler) end
    apply(selected.(), :record, [ignored.()])
  end
end
EX
cp -r capture-config broken-capture
sed -i 's/handler: Subscribers.Events/handler: Missing.Receiver/' broken-capture/config/config.exs

for mode in native actor; do
  for entry in simple saved captured arg separate data missing_data; do
    project=capture-config
    method=$entry
    roles='[[2,42,"Elixir.Subscribers.Events"]]'
    case "$entry" in
      data) roles='[]'; echo Subscribers.Events >expected ;;
      missing_data)
        project=broken-capture
        method=data
        roles='[]'
        echo Missing.Receiver >expected ;;
      separate) echo '{:events, Subscribers.Other}' >expected ;;
      *) echo "{:events, :$entry}" >expected ;;
    esac
    pkg=capture-$mode-$entry
    exn emit-rust "$project" --"$mode" --entry "Subscribers.$method/0" --out-dir "$pkg"
    jq -e --argjson roles "$roles" '
      ([.[] | select(.config_receiver or .receiver_argument) |
        [.line,.column,.atom]] | sort) == $roles
    ' "$pkg/source-aliases.json"
    build_independent_program "$pkg"
    for workers in 1 2 4; do
      env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
        "$pkg/target/debug/exnative-application" >actual 2>stderr
      test ! -s stderr
      diff -u expected actual
    done
  done
  sed 's/MyApp.Handler/Missing.Receiver/g;s/:my_app, :handler)/:subscribers, :options, key path [:handler])/' \
    expected-config-error >expected
  for entry in simple saved captured arg separate; do
    if exn check broken-capture --"$mode" --entry "Subscribers.$entry/0" --diagnostics json >stdout 2>stderr; then
      echo "accepted Missing.Receiver through $entry" >&2
      exit 1
    fi
    tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
    diff -u expected actual
  done
done

# Registry needs the callback exports before final reachability.
# Read a saved map on both sides of a write. A distinct capture
# can still carry the missing module as data in the very same call.
mkdir -p registry-captures/{config,lib};cp capture-config/mix.exs registry-captures/
cat >registry-captures/config/config.exs <<'EX'
import Config
config :subscribers, options: %{handler: Subscribers.Events, other: Subscribers.Other}
EX
cat >registry-captures/lib/subscribers.ex <<'EX'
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
  def simple do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    cb = fn -> Map.fetch!(opts, :handler) end
    Registry.dispatch(name, :event, {cb.(), :record, [:simple]})
  end
  def saved do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    cb = fn -> Map.fetch!(opts, :handler) end
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other))
    Registry.dispatch(name, :event, {cb.(), :record, [:saved]})
  end
  def captured do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    current = Map.fetch!(opts, :handler)
    cb = fn -> current end
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other))
    Registry.dispatch(name, :event, {cb.(), :record, [:captured]})
  end
  def arg do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    cb = fn map -> Map.fetch!(map, :handler) end
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other))
    Registry.dispatch(name, :event, {cb.(opts), :record, [:arg]})
  end
  def fresh do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other))
    latest = Application.fetch_env!(:subscribers, :options)
    cb = fn -> Map.fetch!(latest, :handler) end
    Registry.dispatch(name, :event, {cb.(), :record, [:fresh]})
  end
  def direct do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    Registry.dispatch(name, :event, {(fn -> Map.fetch!(opts, :handler) end).(), :record, [:direct]})
  end
  def distinct do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    ignored = fn -> Map.fetch!(opts, :handler) end
    selected = fn -> Map.fetch!(opts, :other) end
    Registry.dispatch(name, :event, {selected.(), :record, [ignored.()]})
  end
end
EX
cp -r registry-captures broken-registry-captures
sed -i 's/handler: Subscribers.Events/handler: Missing.Receiver/' broken-registry-captures/config/config.exs

for entry in simple saved captured arg direct fresh distinct; do
  project=registry-captures
  case "$entry" in
    fresh)
      project=broken-registry-captures
      roles='[[45,73,"Elixir.Subscribers.Other"]]'
      echo '{:other, true, 42, :fresh}' >expected ;;
    distinct)
      project=broken-registry-captures
      roles='[[2,67,"Elixir.Subscribers.Other"]]'
      echo '{:other, true, 42, Missing.Receiver}' >expected ;;
    *)
      roles='[[2,42,"Elixir.Subscribers.Events"]]'
      echo "{:events, true, 42, :$entry}" >expected ;;
  esac
  pkg=registry-closure-$entry
  exn emit-rust "$project" --actor --entry "Subscribers.$entry/0" --out-dir "$pkg"
  jq -e --argjson roles "$roles" '
    ([.[] | select(.config_receiver or .receiver_argument) |
      [.line,.column,.atom]] | sort) == $roles
  ' "$pkg/source-aliases.json"
  build_independent_program "$pkg"
  for workers in 1 2 4; do
    env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
      "$pkg/target/debug/exnative-application" >actual 2>stderr
    test ! -s stderr
    diff -u expected actual
  done
done

sed 's/MyApp.Handler/Missing.Receiver/g;s/:my_app, :handler)/:subscribers, :options, key path [:handler])/' \
  expected-config-error >expected
for entry in simple saved captured arg direct; do
  if exn check broken-registry-captures --actor --entry "Subscribers.$entry/0" --diagnostics json >stdout 2>stderr; then
    echo "accepted Missing.Receiver in Registry.dispatch through $entry" >&2
    exit 1
  fi
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  diff -u expected actual
done

# Reading in the body observes the setting at invocation. The same
# closure can also run before the write, or a branch can skip the write.
mkdir -p live-reads/{config,lib}
cp capture-config/mix.exs live-reads/
cp capture-config/config/config.exs live-reads/config/
cat >live-reads/lib/subscribers.ex <<'EX'
defmodule Subscribers.Other do
  def record(label), do: IO.inspect({:other, label})
  def record([{pid, value}], label), do: IO.inspect({:other, pid == self(), value, label})
end
defmodule Subscribers.Events do
  def record(label), do: IO.inspect({:events, label})
  def record([{pid, value}], label), do: IO.inspect({:events, pid == self(), value, label})
end
defmodule Subscribers do
  def reader do
    cb = fn -> Map.fetch!(Application.fetch_env!(:subscribers, :options), :handler) end
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other))
    apply(cb.(), :record, [:reader])
  end
  def twice do
    cb = fn -> Map.fetch!(Application.fetch_env!(:subscribers, :options), :handler) end
    apply(cb.(), :record, [:first])
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other))
    apply(cb.(), :record, [:last])
  end
  def conditional do
    cb = fn -> Map.fetch!(Application.fetch_env!(:subscribers, :options), :handler) end
    opts = Application.fetch_env!(:subscribers, :options)
    if System.get_env("OTHER") do
      Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other))
    else
      :ok
    end
    apply(cb.(), :record, [:conditional])
  end
  def via(cb), do: cb.()
  def early do
    cb = fn -> Map.fetch!(Application.fetch_env!(:subscribers, :options), :handler) end
    apply(via(cb), :record, [:early])
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other))
    apply(cb.(), :record, [:last])
  end
  def restored do
    cb = fn -> Map.fetch!(Application.fetch_env!(:subscribers, :options), :handler) end
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, %{handler: Subscribers.Other, other: Subscribers.Events})
    Application.put_env(:subscribers, :options, opts)
    apply(cb.(), :record, [:restored])
  end
  def temporary do
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, %{handler: Missing.Temporary, other: Subscribers.Events})
    Application.put_env(:subscribers, :options, opts)
    apply(Map.fetch!(Application.fetch_env!(:subscribers, :options), :handler), :record, [:temporary])
  end
  def previous do
    Application.put_env(:subscribers, :options, %{handler: Missing.Previous, other: Subscribers.Other})
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, %{handler: Subscribers.Other, other: Subscribers.Events})
    Application.put_env(:subscribers, :options, opts)
    apply(Map.fetch!(Application.fetch_env!(:subscribers, :options), :handler), :record, [:previous])
  end
  def observed do
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, %{handler: Missing.Intermediate, other: Subscribers.Events})
    apply(Map.fetch!(Application.fetch_env!(:subscribers, :options), :handler), :record, [:observed])
    Application.put_env(:subscribers, :options, opts)
    apply(Map.fetch!(Application.fetch_env!(:subscribers, :options), :handler), :record, [:restored])
  end
  def partial do
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, %{handler: Missing.Conditional, other: Subscribers.Events})
    if System.get_env("RESTORE") do
      Application.put_env(:subscribers, :options, opts)
    else
      :ok
    end
    apply(Map.fetch!(Application.fetch_env!(:subscribers, :options), :handler), :record, [:partial])
  end
  def setup do
    name = :event_callbacks
    {:ok, _} = Registry.start_link(keys: :unique, name: name)
    {:ok, _} = Registry.register(name, :event, 42)
    name
  end
  def dispatch do
    name = setup()
    cb = fn -> Map.fetch!(Application.fetch_env!(:subscribers, :options), :handler) end
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other))
    Registry.dispatch(name, :event, {cb.(), :record, [:dispatch]})
  end
  def labeled do
    label = System.get_env("LABEL", "read")
    cb = fn ->
      IO.inspect(label)
      Map.fetch!(Application.fetch_env!(:subscribers, :options), :handler)
    end
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other))
    apply(cb.(), :record, [:labeled])
  end
  def writer do
    opts = Application.fetch_env!(:subscribers, :options)
    cb = fn -> Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other)) end
    cb.()
    apply(Map.fetch!(Application.fetch_env!(:subscribers, :options), :handler), :record, [:writer])
  end
  def rollback do
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Missing.Interim))
    Application.put_env(:subscribers, :options, opts)
    apply(Map.fetch!(Application.fetch_env!(:subscribers, :options), :handler), :record, [:rollback])
  end
  def repeated do
    opts = Application.fetch_env!(:subscribers, :options)
    cb = fn ->
      apply(Map.fetch!(opts, :handler), :record, [:first])
      Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other))
    end
    cb.()
    apply(Map.fetch!(Application.fetch_env!(:subscribers, :options), :handler), :record, [:last])
  end
  def bad_writer do
    opts = Application.fetch_env!(:subscribers, :options)
    cb = fn -> Application.put_env(:subscribers, :options, Map.put(opts, :handler, Missing.Written)) end
    cb.()
    apply(Map.fetch!(Application.fetch_env!(:subscribers, :options), :handler), :record, [:bad_writer])
  end
  def prior_read do
    opts = Application.fetch_env!(:subscribers, :options)
    cb = fn -> Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other)) end
    apply(Map.fetch!(opts, :handler), :record, [:first])
    cb.()
    apply(Map.fetch!(Application.fetch_env!(:subscribers, :options), :handler), :record, [:last])
  end
end
EX
cp -r live-reads live-missing
cp broken-capture/config/config.exs live-missing/config/

for mode in native actor; do
  entries=(reader twice conditional early restored temporary labeled writer rollback repeated prior_read)
  if test "$mode" = actor; then entries+=(dispatch); fi
  for entry in "${entries[@]}"; do
    project=live-reads
    case "$entry" in
      reader)
        project=live-missing
        roles='[[13,73,"Elixir.Subscribers.Other"]]'
        echo '{:other, :reader}' >expected ;;
      dispatch)
        project=live-missing
        roles='[[88,73,"Elixir.Subscribers.Other"]]'
        echo '{:other, true, 42, :dispatch}' >expected ;;
      twice)
        roles='[[2,42,"Elixir.Subscribers.Events"],[20,73,"Elixir.Subscribers.Other"]]'
        printf '%s\n' '{:events, :first}' '{:other, :last}' >expected ;;
      early)
        roles='[[2,42,"Elixir.Subscribers.Events"],[38,73,"Elixir.Subscribers.Other"]]'
        printf '%s\n' '{:events, :early}' '{:other, :last}' >expected ;;
      conditional)
        roles='[[2,42,"Elixir.Subscribers.Events"],[27,75,"Elixir.Subscribers.Other"]]'
        echo '{:events, :conditional}' >expected ;;
      repeated)
        roles='[[2,42,"Elixir.Subscribers.Events"],[117,75,"Elixir.Subscribers.Other"]]'
        printf '%s\n' '{:events, :first}' '{:other, :last}' >expected ;;
      prior_read)
        roles='[[2,42,"Elixir.Subscribers.Events"],[130,84,"Elixir.Subscribers.Other"]]'
        printf '%s\n' '{:events, :first}' '{:other, :last}' >expected ;;
      labeled)
        project=live-missing
        roles='[[98,73,"Elixir.Subscribers.Other"]]'
        printf '%s\n' '"read"' '{:other, :labeled}' >expected ;;
      writer)
        project=live-missing
        roles='[[103,84,"Elixir.Subscribers.Other"]]'
        echo '{:other, :writer}' >expected ;;
      rollback)
        roles='[[2,42,"Elixir.Subscribers.Events"]]'
        echo '{:events, :rollback}' >expected ;;
      temporary)
        roles='[[2,42,"Elixir.Subscribers.Events"]]'
        echo '{:events, :temporary}' >expected ;;
      restored)
        roles='[[2,42,"Elixir.Subscribers.Events"]]'
        echo '{:events, :restored}' >expected ;;
    esac
    pkg=live-$mode-$entry
    exn emit-rust "$project" --"$mode" --entry "Subscribers.$entry/0" --out-dir "$pkg"
    jq -e --argjson roles "$roles" '
      ([.[] | select(.config_receiver or .receiver_argument) |
        [.line,.column,.atom]] | sort) == $roles
    ' "$pkg/source-aliases.json"
    build_independent_program "$pkg"
    for workers in 1 2 4; do
      env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
        "$pkg/target/debug/exnative-application" >actual 2>stderr
      test ! -s stderr
      diff -u expected actual
    done
    if test "$entry" = conditional; then
      echo '{:other, :conditional}' >expected
      for workers in 1 2 4; do
        env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" OTHER=1 \
          "$pkg/target/debug/exnative-application" >actual 2>stderr
        test ! -s stderr
        diff -u expected actual
      done
    fi
  done

  sed 's/MyApp.Handler/Missing.Receiver/g;s/:my_app, :handler)/:subscribers, :options, key path [:handler])/' \
    expected-config-error >expected
  for entry in twice conditional early restored rollback repeated prior_read; do
    if exn check live-missing --"$mode" --entry "Subscribers.$entry/0" --diagnostics json >stdout 2>stderr; then
      echo "accepted a reachable missing module in $entry" >&2
      exit 1
    fi
    tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
    diff -u expected actual
  done
  for entry in previous observed partial bad_writer; do
    case "$entry" in
      previous) missing=Missing.Previous ;;
      observed) missing=Missing.Intermediate ;;
      partial) missing=Missing.Conditional ;;
      bad_writer) missing=Missing.Written ;;
    esac
    sed "s/MyApp.Handler/$missing/g;s/:my_app, :handler)/:subscribers, :options, key path [:handler])/" \
      expected-config-error >expected
    if exn check live-reads --"$mode" --entry "Subscribers.$entry/0" --diagnostics json >stdout 2>stderr; then
      echo "accepted $missing in $entry" >&2
      exit 1
    fi
    tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
    diff -u expected actual
  done
done

source "$(dirname "${BASH_SOURCE[0]}")/independent-closure-branches.sh"
