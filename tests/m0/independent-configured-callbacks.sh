#!/usr/bin/env bash
set -euo pipefail
# Select a callback from a mixed list. The same atom in the label field
# is data. Both startup APIs must preserve the argument positions.
mkdir -p callback-options/{config,lib}
cp configured-handler/mix.exs callback-options/
config=callback-options/config/config.exs
boot=callback-options/config/runtime.exs
source=callback-options/lib/main.ex
cat >"$config" <<'EX'
import Config
config :my_app, :options, callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First
EX
cat >"$source" <<'EX'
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
  def start(mod, label) do
    {:ok, pid} = GenServer.start(mod, label)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def erlang(mod, label) do
    {:ok, pid} = :gen_server.start({:local, :counter}, mod, label, [])
    IO.inspect(:sys.get_state(pid))
    :gen_server.stop(pid)
  end
  def main do
    mod = Keyword.fetch!(Application.fetch_env!(:my_app, :options), :callback)
    start(mod, :fixed)
  end
  def named do
    mod = Keyword.fetch!(Application.fetch_env!(:my_app, :options), :callback)
    erlang(mod, :named)
  end
  def change, do: cycle(1)
  def cycle(n) do
    key = if System.get_env("KEY") == "next", do: :next, else: :callback
    mod = Keyword.fetch!(Application.fetch_env!(:my_app, :options), key)
    start(mod, :elixir)
    erlang(mod, :erlang)
    Application.put_env(:my_app, :options, callback: MyApp.Second, next: MyApp.First, retries: 2, label: MyApp.Second)
    if n > 0, do: cycle(n - 1), else: :ok
  end
  def replace do
    Application.put_env(:my_app, :options, callback: MyApp.Second, retries: 2, label: MyApp.First)
    start(Keyword.fetch!(Application.fetch_env!(:my_app, :options), :callback), :after)
  end
  def invalid do
    mod = Keyword.fetch!(Application.fetch_env!(:my_app, :options), :callback)
    start({:via, mod, :key}, :oops)
  end
  def all do
    main()
    named()
    change()
    replace()
  end
end
EX
reject_callback() {
  if exn check callback-options --actor --entry "MyApp.$1/0" --diagnostics json >stdout 2>stderr; then
    echo "unexpectedly accepted callback in $1" >&2
    exit 1
  fi
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  diff -u expected actual
}

# Numeric siblings widen the stored list. Only the callback, never a
# matching label, supplies init/1. Include the named Erlang variant.
for entry in main named; do
  exn explain-reachability callback-options --actor --entry "MyApp.$entry/0" |
    jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument) |
      [.line,.column,.atom]] == [[2,37,"Elixir.MyApp.First"]]'
done
exn emit-rust callback-options --actor --entry MyApp.change/0 --out-dir callback-cycle
jq -e '[.[] | select(.config_receiver or .receiver_argument) |
  [.line,.column,.atom]] | sort ==
  [[2,37,"Elixir.MyApp.First"],[2,56,"Elixir.MyApp.Second"],
   [36,54,"Elixir.MyApp.Second"],[36,74,"Elixir.MyApp.First"]]' callback-cycle/source-aliases.json
build_independent_program callback-cycle
for workers in 1 2 4; do
  for key in callback next; do
    env -i PATH=/unavailable KEY="$key" EXN_WORKER_THREADS="$workers" \
      callback-cycle/target/debug/exnative-application >actual 2>stderr
    test ! -s stderr
    first=first
    last=second
    if [[ $key == next ]]; then first=second; last=first; fi
    printf '{:%s, :elixir}\n{:%s, :erlang}\n{:%s, :elixir}\n{:%s, :erlang}\n' \
      "$first" "$first" "$last" "$last" | diff -u - actual
  done
done

echo 'error[EXN-GENSERVER]: GenServer needs a literal callback module' >expected
reject_callback invalid
sed -i 's/callback: MyApp.First/callback: 1, callback: MyApp.First/' "$config"
reject_callback main
sed -i 's/callback: 1, callback: MyApp.First/callback: Missing.Start/' "$config"
sed 's/MyApp.Handler/Missing.Start/g;s/:handler)/:options, key path [:callback])/' expected-config-error >expected
reject_callback main

# An earlier missing module cannot reach the unconditional replacement.
exn explain-reachability callback-options --actor --entry MyApp.replace/0 |
  jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument) |
    [.line,.column,.atom]] == [[40,54,"Elixir.MyApp.Second"]]'
sed -i 's/callback: Missing.Start/callback: MyApp.First/' "$config"
sed -i 's/callback: MyApp.Second, next:/callback: Missing.Late, next:/' "$source"
sed 's/MyApp.Handler/Missing.Late/g;s/:handler)/:options, key path [:callback])/' expected-config-error >expected
reject_callback change
sed -i 's/callback: Missing.Late/callback: String.to_atom(System.get_env("MOD", "Elixir.MyApp.First"))/' "$source"
sed 's|config/runtime.exs|An application write|;s/:directory)/:options, key path [:callback])/' expected-unbounded-directory >expected
reject_callback change

# A whole-list write after the recursive lookup omits :next. Missing
# keys raise in fetch! and cannot supply a different callback.
sed -i 's/callback: String.to_atom(System.get_env("MOD", "Elixir.MyApp.First"))/callback: MyApp.Second/' "$source"
check_callback_program() {
  local out=$1 initial=$2
  exn emit-rust callback-options --actor --entry MyApp.all/0 --out-dir "$out"
  jq -e --arg initial "Elixir.MyApp.$initial" '[.[] | select(.config_receiver or .receiver_argument) |
    [.line,.column,.atom]] | sort ==
    [[2,37,$initial],[2,56,"Elixir.MyApp.Second"],[36,54,"Elixir.MyApp.Second"],
     [36,74,"Elixir.MyApp.First"],[40,54,"Elixir.MyApp.Second"]]' "$out/source-aliases.json"
  build_independent_program "$out"
  for workers in 1 2 4; do
    for key in callback next; do
      env -i PATH=/unavailable KEY="$key" EXN_WORKER_THREADS="$workers" \
        "$out/target/debug/exnative-application" >actual 2>stderr
      test ! -s stderr
      first=${initial,,}
      before=$first
      after=second
      if [[ $key == next ]]; then before=second; after=first; fi
      printf '{:%s, :fixed}\n{:%s, :named}\n{:%s, :elixir}\n{:%s, :erlang}\n{:%s, :elixir}\n{:%s, :erlang}\n{:second, :after}\n' \
        "$first" "$first" "$before" "$before" "$after" "$after" | diff -u - actual
    done
  done
}
check_callback_program callback-combined First
cat >"$boot" <<'EX'
import Config
config :my_app, :options, callback: MyApp.Second
EX
check_callback_program callback-boot Second
mv "$boot" callback-runtime.saved

# A present number followed by a valid duplicate is never an absent key.
sed -i 's/callback: MyApp.Second, next: MyApp.First/callback: MyApp.Second, next: 42, next: MyApp.First/' "$source"
echo 'error[EXN-GENSERVER]: GenServer needs a literal callback module' >expected
reject_callback change

# A named Erlang start still receives its address first when a timeout
# is present. Verify the registration while the server is alive.
sed -i 's/:counter}, mod, label, \[\])/:counter}, mod, label, [timeout: :infinity])/
  /^    :gen_server.stop(pid)/i\    true = Process.whereis(:counter) == pid' "$source"

# A default alias is used only by a caller that can select the omitted
# field. The same function reached from change/0 always has both keys.
sed -i 's/next: 42, next: MyApp.First/next: MyApp.First/
  s/mod = Keyword.fetch!(Application.fetch_env!(:my_app, :options), key)/mod = Keyword.get(Application.fetch_env!(:my_app, :options), key, MyApp.Third)/
  /^    replace()$/a\    cycle(0)' "$source"
cat >>"$source" <<'EX'
defmodule MyApp.Third do
  use GenServer
  @impl true
  def init(label), do: {:ok, {:third, label}}
end
EX
exn explain-reachability callback-options --actor --entry MyApp.change/0 |
  jq -e '[.source_aliases[] | select(.line==34 and .column==71) |
    [.atom,.receiver_argument]] == [["Elixir.MyApp.Third",false]]'
exn emit-rust callback-options --actor --entry MyApp.all/0 --out-dir callback-default
jq -e '[.[] | select(.config_receiver or .receiver_argument) |
  [.line,.column,.atom]] | sort ==
  [[2,37,"Elixir.MyApp.First"],[2,56,"Elixir.MyApp.Second"],
   [34,71,"Elixir.MyApp.Third"],[37,54,"Elixir.MyApp.Second"],
   [37,74,"Elixir.MyApp.First"],[41,54,"Elixir.MyApp.Second"]]' callback-default/source-aliases.json
build_independent_program callback-default
for workers in 1 2 4; do
  for key in callback next; do
    env -i PATH=/unavailable KEY="$key" EXN_WORKER_THREADS="$workers" \
      callback-default/target/debug/exnative-application >actual 2>stderr
    test ! -s stderr
    before=first
    after=second
    final=second
    if [[ $key == next ]]; then before=second; after=first; final=third; fi
    {
      printf '{:first, :fixed}\n{:first, :named}\n'
      printf '{:%s, :elixir}\n{:%s, :erlang}\n' "$before" "$before" "$after" "$after"
      printf '{:second, :after}\n{:%s, :elixir}\n{:%s, :erlang}\n' "$final" "$final"
    } | diff -u - actual
  done
done

# The adjacent get returns the same default as ordinary data.
sed -i '/^    mod = Keyword.get/a\    label = Keyword.get(Application.fetch_env!(:my_app, :options), :absent, MyApp.Third)\n    IO.inspect(label)' "$source"
exn explain-reachability callback-options --actor --entry MyApp.all/0 |
  jq -e '[.source_aliases[] | select(.atom=="Elixir.MyApp.Third" and .role=="value") |
    [.line,.receiver_argument]] | sort == [[34,true],[35,false]]'

# get/2 has no explicit fallback. The implicit nil is impossible until
# replace/0 removes :next. Check both entries in the same source file.
sed -i '/^    label = Keyword.get/d; /^    IO.inspect(label)$/d; s/, key, MyApp.Third)/, key)/' "$source"
exn explain-reachability callback-options --actor --entry MyApp.change/0 |
  jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument) |
    [.line,.column,.atom]] | sort ==
    [[2,37,"Elixir.MyApp.First"],[2,56,"Elixir.MyApp.Second"],
     [37,54,"Elixir.MyApp.Second"],[37,74,"Elixir.MyApp.First"]]'
echo 'error[EXN-GENSERVER]: GenServer needs a literal callback module' >expected
reject_callback all

# Keep the selector finite and test a numeric first value. Then allow
# the selector to reach every stored key, including the retry count.
sed -i 's/mod = Keyword.get(Application.fetch_env!(:my_app, :options), key)/mod = Keyword.fetch!(Application.fetch_env!(:my_app, :options), key)/' "$source"
sed -i 's/callback: MyApp.First/callback: 1, callback: MyApp.First/' "$config"
reject_callback change
sed -i 's/callback: 1, callback:/callback:/' "$config"
echo 'import Config
config :my_app, :options, callback: 1' >"$boot"
sed 's/:directory)/:options, key path [:callback])/' expected-unbounded-directory >expected
reject_callback change
mv "$boot" callback-numeric.saved
sed -i 's/key = if System.*/key = String.to_atom(System.get_env("KEY", "next"))/' "$source"
echo 'error[EXN-GENSERVER]: GenServer needs a literal callback module' >expected
reject_callback change

# A list can be bound before the first write allocates its cell. Copy
# the binding and verify the precise source site after the replacement.
sed -i '/^  def main do$/,$d' "$source"
cat >>"$source" <<'EX'
  def bound do
    opts = [callback: MyApp.Second, retries: 1, label: MyApp.First]
    copy = opts
    Application.put_env(:my_app, :options, copy)
    start(Keyword.fetch!(Application.fetch_env!(:my_app, :options), :callback), :alias)
  end
end
EX
check_bound_callback() {
  local entry=$1 sites=$2
  exn emit-rust callback-options --actor --entry "MyApp.$entry/0" --out-dir "callback-$entry"
  jq -e --argjson sites "$sites" '[.[] | select(.config_receiver or .receiver_argument) |
    [.line,.column,.atom]] | sort == $sites' "callback-$entry/source-aliases.json"
  build_independent_program "callback-$entry"
  for workers in 1 2 4; do
    env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
      "callback-$entry/target/debug/exnative-application" >actual 2>stderr
    test ! -s stderr
    diff -u expected-state actual
  done
}

echo '{:second, :alias}' >expected-state
check_bound_callback bound '[[24,23,"Elixir.MyApp.Second"]]'
sed -i 's/callback: MyApp.Second/callback: Missing.Applied/' "$source"
sed 's/MyApp.Handler/Missing.Applied/g;s/:handler)/:options, key path [:callback])/' expected-config-error >expected
reject_callback bound
sed -i 's/callback: Missing.Applied/callback: String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second"))/' "$source"
sed 's|config/runtime.exs|An application write|;s/:directory)/:options, key path [:callback])/' expected-unbounded-directory >expected
reject_callback bound
sed -i 's/callback: String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second"))/callback: 7, callback: MyApp.Second/' "$source"
echo 'error[EXN-GENSERVER]: GenServer needs a literal callback module' >expected
reject_callback bound

# The same helper stores two equal layouts. Both names also occur as
# ordinary labels. The second call with the rebound list uses Erlang.
sed -i 's/callback: 7, callback: MyApp.Second/callback: MyApp.Second/;$d' "$source"
cat >>"$source" <<'EX'
  def set(opts), do: Application.put_env(:my_app, :options, opts)
  def save(opts), do: set(opts)
  def forwarded do
    opts = [callback: MyApp.Second, retries: 1, label: MyApp.First]
    save(opts)
    start(Keyword.fetch!(Application.fetch_env!(:my_app, :options), :callback), :forwarded)
    opts = [callback: MyApp.First, retries: 1, label: MyApp.Second]
    save(opts)
    erlang(Keyword.fetch!(Application.fetch_env!(:my_app, :options), :callback), :rebound)
  end
end
EX
printf '{:second, :forwarded}\n{:first, :rebound}\n' >expected-state
check_bound_callback forwarded '[[32,23,"Elixir.MyApp.Second"],[35,23,"Elixir.MyApp.First"]]'
sed -i 's/callback: MyApp.First/callback: Missing.Applied/' "$source"
sed 's/MyApp.Handler/Missing.Applied/g;s/:handler)/:options, key path [:callback])/' expected-config-error >expected
reject_callback forwarded
sed -i 's/callback: Missing.Applied/callback: String.to_atom(System.get_env("MOD", "Elixir.MyApp.First"))/' "$source"
sed 's|config/runtime.exs|An application write|;s/:directory)/:options, key path [:callback])/' expected-unbounded-directory >expected
reject_callback forwarded

# Reading the old list as data does not start its configured server.
# The replacement can safely displace a name absent from the program.
sed -i 's/callback: MyApp.First/callback: Missing.Stale/' "$config"
sed -i '/^  def set(opts)/,$d
  s/^  def bound do$/  def displayed do\n    IO.inspect(Application.fetch_env!(:my_app, :options))/' "$source"
echo 'end' >>"$source"
printf '%s\n' '[callback: Missing.Stale, next: MyApp.Second, retries: 3, label: MyApp.First]' \
  '{:second, :alias}' >expected-state
check_bound_callback displayed '[[25,23,"Elixir.MyApp.Second"]]'

# Contrast an unused snapshot with a dispatch before the write.
sed -i 's/IO.inspect(Application.fetch_env!(:my_app, :options))/_old = Application.fetch_env!(:my_app, :options)/' "$source"
exn explain-reachability callback-options --actor --entry MyApp.displayed/0 |
  jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument) |
    [.line,.column,.atom]] == [[25,23,"Elixir.MyApp.Second"]]'
sed -i 's/_old = Application.fetch_env!(:my_app, :options)/start(Keyword.fetch!(Application.fetch_env!(:my_app, :options), :callback), :before)/' "$source"
sed 's/MyApp.Handler/Missing.Stale/g;s/:handler)/:options, key path [:callback])/' expected-config-error >expected
reject_callback displayed

# A value captured before the write still selects the old callback,
# even if both calls happen after the replacement.
sed -i 's/def displayed do/def retained do/
  s/start(Keyword.fetch!(Application.fetch_env!(:my_app, :options), :callback), :before)/old = Application.fetch_env!(:my_app, :options)/
  /^    start(Keyword.*:alias)$/a\    start(Keyword.fetch!(old, :callback), :snapshot)' "$source"
reject_callback retained
sed -i 's/callback: Missing.Stale/callback: MyApp.First/' "$config"
printf '{:second, :alias}\n{:first, :snapshot}\n' >expected-state
check_bound_callback retained '[[2,37,"Elixir.MyApp.First"],[25,23,"Elixir.MyApp.Second"]]'

# Each path keeps the pre-write settings alive across the replacement.
# Check the diagnostic even when a later read starts the new server.
cp "$source" retained.ex
cp "$config" retained-config.exs
sed -i '/^  def retained do$/,$d' "$source"
cat >>"$source" <<'EX'
  def launch do
    old = Application.fetch_env!(:my_app, :options)
    Application.put_env(:my_app, :options, callback: MyApp.Second, retries: 1, label: MyApp.First)
    {:ok, pid} = GenServer.start(MyApp.Srv, old)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
    start(Keyword.fetch!(Application.fetch_env!(:my_app, :options), :callback), :current)
  end
  def message do
    old = Application.fetch_env!(:my_app, :options)
    Application.put_env(:my_app, :options, callback: MyApp.Second, retries: 1, label: MyApp.First)
    send(self(), {:old, old})
    receive do
      {:old, opts} -> IO.inspect(apply(Keyword.fetch!(opts, :callback), :init, [:probe]))
    end
    start(Keyword.fetch!(Application.fetch_env!(:my_app, :options), :callback), :current)
  end
  def wrapped do
    state = %{old: Application.fetch_env!(:my_app, :options)}
    Application.put_env(:my_app, :options, callback: MyApp.Second, retries: 1, label: MyApp.First)
    IO.inspect(apply(Keyword.fetch!(state.old, :callback), :init, [:probe]))
    start(Keyword.fetch!(Application.fetch_env!(:my_app, :options), :callback), :current)
  end
  def table do
    id = :ets.new(:opts, [:set])
    :ets.insert(id, {:old, Application.fetch_env!(:my_app, :options)})
    Application.put_env(:my_app, :options, callback: MyApp.Second, retries: 1, label: MyApp.First)
    IO.inspect(apply(Keyword.fetch!(:ets.lookup_element(id, :old, 2), :callback), :init, [:probe]))
    start(Keyword.fetch!(Application.fetch_env!(:my_app, :options), :callback), :current)
  end
end
defmodule MyApp.Srv do
  use GenServer
  @impl true
  def init(opts) do
    IO.inspect(apply(Keyword.fetch!(opts, :callback), :init, [:probe]))
    {:ok, :done}
  end
end
EX
sed -i 's/callback: MyApp.First/callback: Missing.Old/' "$config"
sed 's/MyApp.Handler/Missing.Old/g;s/:handler)/:options, key path [:callback])/' expected-config-error >expected
for entry in launch message wrapped table; do
  reject_callback "$entry"
done
sed -i -E 's/retries: [13], //g' "$source" "$config"
for entry in launch message wrapped table; do
  reject_callback "$entry"
done
# A match in tail position returns the entire list. An unused name
# does not make the value sent to another process disappear.
sed -i '/^  def message do$/i\  def snap, do: (_old = Application.fetch_env!(:my_app, :options))
  /^  def message do$/,/^  end$/s/old = Application.fetch_env!(:my_app, :options)/old = snap()/' "$source"
reject_callback message
cp retained.ex "$source"
cp retained-config.exs "$config"

# Without any later dispatch on the same setting, only init/1 can
# establish that the saved callback is a module reference.
cp "$source" retained.ex
cp "$config" retained-config.exs
sed -i '/^  def retained do$/,$d' "$source"
cat >>"$source" <<'EX'
  def launch do
    old = Application.fetch_env!(:my_app, :options)
    Application.put_env(:my_app, :options, callback: MyApp.Second, retries: 1, label: MyApp.First)
    {:ok, pid} = GenServer.start(MyApp.Srv, old)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
end
defmodule MyApp.Srv do
  use GenServer
  @impl true
  def init(opts) do
    IO.inspect(apply(Keyword.fetch!(opts, :callback), :init, [:probe]))
    {:ok, :done}
  end
end
EX
printf '{:ok, {:first, :probe}}\n:done\n' >expected-state
check_bound_callback launch '[[2,37,"Elixir.MyApp.First"],[26,34,"Elixir.MyApp.Srv"]]'
sed -i 's/callback: MyApp.First/callback: Missing.Old/' "$config"
sed 's/MyApp.Handler/Missing.Old/g;s/:handler)/:options, key path [:callback])/' expected-config-error >expected
reject_callback launch

# Printing the same field in init/1 keeps it an ordinary atom.
sed -i 's/def launch do/def print_option do/
  s/IO.inspect(apply(Keyword.fetch!(opts, :callback), :init, \[:probe\]))/IO.inspect(Keyword.fetch!(opts, :callback))/' "$source"
printf 'Missing.Old\n:done\n' >expected-state
check_bound_callback print_option '[[26,34,"Elixir.MyApp.Srv"]]'
cp retained.ex "$source"
cp retained-config.exs "$config"

source "$(dirname "${BASH_SOURCE[0]}")/independent-callback-updates.sh"
