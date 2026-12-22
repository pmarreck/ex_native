# Check both the message that reaches receive and the snapshot held
# by its payload. The same atom also occurs as unrelated data.
mkdir -p callback-messages/send/{config,lib}
cp expected-config-error callback-messages/
(
cd callback-messages
cat >send/mix.exs <<'EX'
defmodule MyApp.MixProject do
  use Mix.Project
  def project, do: [app: :my_app, version: "0.1.0"]
end
EX
cat >send/config/config.exs <<'EX'
import Config
config :my_app, :map, %{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First}
config :my_app, :other, %{callback: MyApp.First, retries: 3}
EX
cat >send/lib/main.ex <<'EX'
defmodule MyApp.First do
  use GenServer
  @impl true
  def init(label), do: {:ok, {:first, label}}
end
defmodule MyApp.Second do
  use GenServer
  @impl true
  def init(label), do: {:ok, {:second, label}}
end
defmodule MyApp do
  def copied do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, Missing.Later))
    Application.put_env(:my_app, :other, opts)
    Application.put_env(:my_app, :other, %{callback: MyApp.Second, retries: 1})
    send(self(), {:saved, opts})
    pair = receive do
      {:saved, value} -> Map.fetch(value, :callback)
    end
    cb = fn ->
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :copied)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
end
EX
for project in alt clash reply timer wildcard after missing guarded variable; do
  cp -R send "$project"
done
sed -i '2s/MyApp.First/Missing.Live/' missing/config/config.exs
sed -i '/send(self(), {:saved, opts})/i\    send(self(), {:other, %{callback: MyApp.Second, retries: 3}})' alt/lib/main.ex
# parser corpus: captured callback-message
sed 's/{:other, %/{:saved, %/' alt/lib/main.ex >clash/lib/main.ex
capture_parser_source callback-message clash/lib/main.ex
# parser corpus: captured callback-message
sed 's/send(self(), {:other, %\(.*\)})/GenServer.reply({self(), :saved}, %\1)/' alt/lib/main.ex >reply/lib/main.ex
capture_parser_source callback-message reply/lib/main.ex
# parser corpus: captured callback-message
sed 's/send(self(), {:other, %\(.*\)})/Process.send_after(self(), {:saved, %\1}, 0)/' alt/lib/main.ex >timer/lib/main.ex
capture_parser_source callback-message timer/lib/main.ex
sed -i 's/{:saved, value}/{_, value}/' wildcard/lib/main.ex
sed -i '/{:saved, value}/a\    after\n      0 -> :error' after/lib/main.ex
# parser corpus: captured callback-message
sed 's/{:saved, value} ->/{:saved, value} when is_map(value) ->/' send/lib/main.ex >guarded/lib/main.ex
capture_parser_source callback-message guarded/lib/main.ex
# parser corpus: captured callback-message
sed 's/send(self(), {:other, \(%.*\)})/msg = {:saved, \1}\n    send(self(), msg)/' alt/lib/main.ex >variable/lib/main.ex
capture_parser_source callback-message variable/lib/main.ex
for project in send alt; do
  pkg="$project-out"
  exn emit-rust "$project" --actor --entry MyApp.copied/0 --out-dir "$pkg"
  jq -e '
    [.[] | select(.config_receiver or .receiver_argument) |
      [(.file|split("/")[-1]),.line,.column,.atom]] == [["config.exs",2,35,"Elixir.MyApp.First"]]
  ' "$pkg/source-aliases.json"
  build_independent_program "$pkg"
  echo '{:first, :copied}' >expected
  for workers in 1 2 4; do
    env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
      "$pkg/target/debug/exnative-application" >actual 2>stderr
    test ! -s stderr
    diff -u expected actual
  done
done

# An earlier message with the same tag wins. Timers may also race
# the send. A wildcard or timeout requires a separate proof.
for project in clash reply timer wildcard after guarded variable; do
  if exn check "$project" --actor --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr; then
    echo "assumed an unproven callback message in $project" >&2
    exit 1
  fi
  message='GenServer needs a literal callback module'
  case "$project" in
    wildcard|guarded) line=27 ;;
    after) line=29 ;;
    *)
      line=28
      if [[ $project == variable ]]; then line=29; fi
      message+='. Cannot prove which message tagged "saved" supplies the callback.'
      ;;
  esac
  tail -n1 stderr | jq -e --argjson line "$line" --arg message "$message" '
    .code == "EXN-GENSERVER" and .severity == "error" and .message == $message and
    .span.line == $line and .span.column == 36 and .path == ["MyApp.copied/0"]'
done
if exn check missing --actor --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr; then
  echo 'accepted missing callback in a self-sent snapshot' >&2
  exit 1
fi
sed 's/MyApp.Handler/Missing.Live/g;s/:handler)/:map, key path [:callback])/' expected-config-error >expected
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
diff -u expected actual
)
