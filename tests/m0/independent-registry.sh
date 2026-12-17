# Sourced by independent-applications.sh in the separate Mix and Rust builds.
mkdir -p subscribers/lib subscribers/config
cat > subscribers/mix.exs <<'EX'
defmodule Subscribers.MixProject do
  use Mix.Project
  def project, do: [app: :subscribers, version: "0.1.0"]
end
EX
cat > subscribers/config/config.exs <<'EX'
import Config
config :subscribers, targets: [{Subscribers.Events, :record}, {Subscribers.Events, :label}]
EX
cat > subscribers/lib/subscribers.ex <<'EX'
defmodule Subscribers.Events do
  def record([{pid, value}], label), do: IO.inspect({pid == self(), value, label})
end

defmodule Subscribers do
  def main do
    name = :event_callbacks
    {:ok, _} = Registry.start_link(keys: :unique, name: name)
    {:ok, _} = Registry.register(name, :event, 42)
    [{module, function}, {label, _}] = Application.fetch_env!(:subscribers, :targets)
    :ok = Registry.dispatch(name, :event, {module, function, [label]})
    :ok = forward(name, module, function, label)
    :ok = forward(name, Subscribers.Events, :record, Subscribers.Events)
    :ok = Registry.dispatch(name, :event, {Subscribers.Events, :record, [Subscribers.Events]})
  end

  defp forward(name, module, function, label) do
    Registry.dispatch(name, :event, {module, function, [label]}, parallel: false)
  end
end
EX

if [[ $mode == oracle ]]; then
  (cd subscribers && mix compile)
fi
observe subscribers actor Subscribers.main registered
test "$(grep -Fxc '{true, 42, Subscribers.Events}' "$out/registered")" = 4

if [[ $mode == rust ]]; then
  exn explain-reachability subscribers --actor >registry.json
  jq -e '
    [.source_aliases[] | select(.atom == "Elixir.Subscribers.Events")] |
    (map(select(.config_path)) | sort_by(.column) | map(.config_receiver) == [true, false]) and
    (map(select(.role == "value")) | sort_by(.line, .column) | map(.receiver_argument) == [true, false, true, false])
  ' registry.json
  sed -i 's/^defmodule Subscribers.Events do/defmodule Subscribers.Other do/' subscribers/lib/subscribers.ex
  if exn check subscribers --actor >stdout 2>stderr; then
    echo 'missing Registry callback module accepted' >&2
    exit 1
  fi
  grep -F 'error[EXN-CONFIG-MODULE]' stderr
fi
