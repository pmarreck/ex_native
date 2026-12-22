# Sourced after the saved-list checks. Reuse their project and assertions.
# The same getter supplies a callback and an inspected value. Each
# invocation must retain the snapshot it actually observed.
sed -i '/^  def retained do$/,$d' "$source"
cat >>"$source" <<'EX'
  def lookup, do: Keyword.fetch!(Application.fetch_env!(:my_app, :options), :callback)
  def read, do: lookup()
  def label, do: Keyword.fetch!(Application.fetch_env!(:my_app, :options), :label)
  def observed, do: IO.inspect(read())
  def original, do: start(read(), :returned)
  def inspect_then_swap do
    observed()
    Application.put_env(:my_app, :options, callback: MyApp.Second, retries: 1, label: MyApp.Second)
    erlang(read(), :changed)
  end
  def both do
    original()
    IO.inspect(label())
    inspect_then_swap()
  end
  def invalid, do: start({:via, read(), :key}, :oops)
  def mixed do
    callback = if System.get_env("KEY") == "ok", do: read(), else: 42
    start(callback, :mixed)
  end
end
EX
exn explain-reachability callback-options --actor --entry MyApp.observed/0 |
  jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument)] == []'
printf '{:first, :returned}\nMyApp.First\nMyApp.First\n{:second, :changed}\n' >expected-state
check_bound_callback both '[[2,37,"Elixir.MyApp.First"],[30,54,"Elixir.MyApp.Second"]]'
echo 'error[EXN-GENSERVER]: GenServer needs a literal callback module' >expected
reject_callback invalid
reject_callback mixed
sed -i 's/callback: MyApp.First/callback: Missing.Old/' "$config"
printf 'Missing.Old\n{:second, :changed}\n' >expected-state
check_bound_callback inspect_then_swap '[[30,54,"Elixir.MyApp.Second"]]'
sed 's/MyApp.Handler/Missing.Old/g;s/:handler)/:options, key path [:callback])/' expected-config-error >expected
reject_callback original
reject_callback both
sed -i 's/callback: Missing.Old/callback: MyApp.First/' "$config"
sed -i 's/callback: MyApp.Second/callback: Missing.New/' "$source"
sed 's/MyApp.Handler/Missing.New/g;s/:handler)/:options, key path [:callback])/' expected-config-error >expected
reject_callback both
sed -i 's/callback: Missing.New/callback: String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second"))/' "$source"
sed 's|config/runtime.exs|An application write|;s/:directory)/:options, key path [:callback])/' expected-unbounded-directory >expected
reject_callback both

# The helper can also return the whole list. A subsequent read after
# replacement and the captured list must see different callbacks.
sed -i '$d' "$source"
cat >>"$source" <<'EX'
  def opts, do: Application.fetch_env!(:my_app, :options)
  def through, do: Keyword.fetch!(opts(), :callback)
  def chain, do: start(through(), :chain)
  def saved do
    old = opts()
    Application.put_env(:my_app, :options, callback: MyApp.Second, retries: 1, label: MyApp.First)
    start(Keyword.fetch!(old, :callback), :saved)
    erlang(through(), :new)
  end
  def snapshots do
    chain()
    saved()
  end
end
EX
printf '{:first, :chain}\n{:first, :saved}\n{:second, :new}\n' >expected-state
check_bound_callback snapshots '[[2,37,"Elixir.MyApp.First"],[48,54,"Elixir.MyApp.Second"]]'
sed -i 's/callback: MyApp.First/callback: Missing.Old/' "$config"
sed 's/MyApp.Handler/Missing.Old/g;s/:handler)/:options, key path [:callback])/' expected-config-error >expected
reject_callback chain
reject_callback saved

# Two helpers select different fields of the same list on opposite
# sides of the write. The other field in each version is unavailable.
cp "$source" getter-source.ex
sed -i 's/inspect_then_swap/selected_fields/g
  s/^    observed()$/    start(label(), :from_label)/
  /^    Application.put_env(.*String.to_atom/c\    Application.put_env(:my_app, :options, callback: MyApp.Second, retries: 1, label: Missing.Unused)' "$source"
printf '{:first, :from_label}\n{:second, :changed}\n' >expected-state
check_bound_callback selected_fields '[[2,89,"Elixir.MyApp.First"],[30,54,"Elixir.MyApp.Second"]]'
cp getter-source.ex "$source"

# An argument can carry the old list or perform the replacement before
# the getter runs. A recursive call reads the new value on its next step.
sed -i '$d' "$source"
cat >>"$source" <<'EX'
  def via_arg(opts), do: start(Keyword.fetch!(opts, :callback), :arg)
  def boundary do
    old = Application.fetch_env!(:my_app, :options)
    Application.put_env(:my_app, :options, callback: MyApp.Second, retries: 1, label: MyApp.First)
    via_arg(old)
    via_arg(Application.fetch_env!(:my_app, :options))
  end
  def getter(_effect), do: Application.fetch_env!(:my_app, :options)
  def writing do
    new = getter(Application.put_env(:my_app, :options, callback: MyApp.Second, retries: 1, label: MyApp.First))
    start(Keyword.fetch!(new, :callback), :effect)
  end
  def alternate, do: alternate(1)
  def alternate(n) do
    start(read(), :step)
    Application.put_env(:my_app, :options, callback: MyApp.Second, retries: 1, label: MyApp.First)
    if n > 0, do: alternate(n - 1), else: :ok
  end
end
EX
reject_callback boundary
reject_callback alternate
echo '{:second, :effect}' >expected-state
check_bound_callback writing '[[65,67,"Elixir.MyApp.Second"]]'
sed -i 's/callback: Missing.Old/callback: MyApp.First/' "$config"
printf '{:first, :arg}\n{:second, :arg}\n' >expected-state
check_bound_callback boundary '[[2,37,"Elixir.MyApp.First"],[59,54,"Elixir.MyApp.Second"]]'
printf '{:first, :step}\n{:second, :step}\n' >expected-state
check_bound_callback alternate '[[2,37,"Elixir.MyApp.First"],[71,54,"Elixir.MyApp.Second"]]'

# Following a wrapper that only returns the list must preserve the
# snapshot, including when the same wrapper is called after the write.
sed -i '$d' "$source"
cat >>"$source" <<'EX'
  def opts2, do: opts()
  def delegated do
    old = opts2()
    Application.put_env(:my_app, :options, callback: MyApp.Second, retries: 1, label: MyApp.First)
    start(Keyword.fetch!(old, :callback), :saved)
    erlang(Keyword.fetch!(opts2(), :callback), :new)
  end
end
EX
printf '{:first, :saved}\n{:second, :new}\n' >expected-state
check_bound_callback delegated '[[2,37,"Elixir.MyApp.First"],[77,54,"Elixir.MyApp.Second"]]'
sed -i 's/callback: MyApp.First/callback: Missing.Old/' "$config"
sed 's/MyApp.Handler/Missing.Old/g;s/:handler)/:options, key path [:callback])/' expected-config-error >expected
reject_callback delegated

# Replacing the callback through a helper discards that field only.
# The startup list contains Missing.Old, including in the batch case.
sed -i '/^  def lookup,/,$d' "$source"
cat >>"$source" <<'EX'
  def first, do: Application.fetch_env!(:my_app, :options)
  def read, do: Keyword.fetch!(Application.fetch_env!(:my_app, :options), :callback)
  def stored do
    Application.put_env(:my_app, :options, Keyword.put(first(), :callback, MyApp.Second))
    start(read(), :stored)
  end
  def batch do
    Application.put_all_env(my_app: [options: [callback: MyApp.Second, retries: 1, label: MyApp.First]])
    start(read(), :batch)
  end
  def retained_update do
    old = first()
    Application.put_env(:my_app, :options, Keyword.put(first(), :callback, MyApp.Second))
    start(Keyword.fetch!(old, :callback), :before)
    start(read(), :after)
  end
  def shared do
    old = first()
    send(self(), {:hold, old})
    Application.put_env(:my_app, :options, Keyword.put(old, :callback, MyApp.Second))
    receive do
      {:hold, opts} -> IO.inspect(apply(Keyword.fetch!(opts, :callback), :init, [:probe]))
    end
    start(read(), :new)
  end
end
EX
echo '{:second, :stored}' >expected-state
check_bound_callback stored '[[26,76,"Elixir.MyApp.Second"]]'
echo '{:second, :batch}' >expected-state
check_bound_callback batch '[[30,58,"Elixir.MyApp.Second"]]'
reject_callback retained_update
reject_callback shared
sed -i 's/callback: Missing.Old/callback: MyApp.First/' "$config"
printf '{:first, :before}\n{:second, :after}\n' >expected-state
check_bound_callback retained_update '[[2,37,"Elixir.MyApp.First"],[35,76,"Elixir.MyApp.Second"]]'
printf '{:ok, {:first, :probe}}\n{:second, :new}\n' >expected-state
check_bound_callback shared '[[2,37,"Elixir.MyApp.First"],[42,72,"Elixir.MyApp.Second"]]'
sed -i 's/Keyword.put(first(), :callback, MyApp.Second)/Keyword.put(first(), :callback, Missing.Applied)/' "$source"
sed 's/MyApp.Handler/Missing.Applied/g;s/:handler)/:options, key path [:callback])/' expected-config-error >expected
reject_callback stored
sed -i 's/:callback, Missing.Applied)/:callback, String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second")))/' "$source"
sed 's|config/runtime.exs|An application write|;s/:directory)/:options, key path [:callback])/' expected-unbounded-directory >expected
reject_callback stored
sed -i 's/:callback, String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second")))/:callback, 42)/' "$source"
echo 'error[EXN-GENSERVER]: GenServer needs a literal callback module' >expected
reject_callback stored

# Updating a label preserves the configured callback and its source
# position. The new label stays ordinary data.
sed -i '$d' "$source"
cat >>"$source" <<'EX'
  def unrelated do
    Application.put_env(:my_app, :options, Keyword.put(first(), :label, MyApp.Second))
    start(read(), :unrelated)
  end
end
EX
echo '{:first, :unrelated}' >expected-state
check_bound_callback unrelated '[[2,37,"Elixir.MyApp.First"]]'
sed -i 's/callback: MyApp.First/callback: Missing.Old/' "$config"
sed 's/MyApp.Handler/Missing.Old/g;s/:handler)/:options, key path [:callback])/' expected-config-error >expected
reject_callback unrelated

# A mailbox snapshot remains observable even when the later setting
# is never read. Unrelated tags cannot feed this receive clause.
sed -i '/^  def first, do: Application.fetch_env!/,$d' "$source"
cat >>"$source" <<'EX'
  def first, do: Application.fetch_env!(:my_app, :options)
  def mailed do
    new = Keyword.put(first(), :label, MyApp.Second)
    send(self(), {:other, Application.fetch_env!(:my_app, :data)})
    send(self(), {:saved, new})
    Application.put_env(:my_app, :other, new)
    Application.put_env(:my_app, :options, callback: MyApp.Second)
    receive do
      {:saved, opts} -> IO.inspect(apply(Keyword.fetch!(opts, :callback), :init, [:saved]))
    end
  end
end
EX
echo 'config :my_app, :data, callback: Missing.Unrelated' >>"$config"
reject_callback mailed
sed -i 's/callback: Missing.Old/callback: MyApp.First/' "$config"
echo '{:ok, {:first, :saved}}' >expected-state
check_bound_callback mailed '[[2,37,"Elixir.MyApp.First"]]'
sed -i 's/{:saved, opts}/{:other, opts}/' "$source"
sed 's/MyApp.Handler/Missing.Unrelated/g;s/:handler)/:data, key path [:callback])/' expected-config-error >expected
reject_callback mailed

# A local put replaces the callback even when its base comes from a
# mixed list in the application environment. No application write is needed.
sed -i '/^  def first, do: Application.fetch_env!/,$d' "$source"
cat >>"$source" <<'EX'
  def first, do: Application.fetch_env!(:my_app, :options)
  def local do
    opts = Keyword.put(first(), :callback, MyApp.Second)
    start(Keyword.fetch!(opts, :callback), :local)
  end
  def saved_local do
    opts = Keyword.put(first(), :callback, MyApp.Second)
    callback = Keyword.fetch!(opts, :callback)
    changed = Keyword.put(opts, :callback, MyApp.First)
    start(callback, :saved)
    erlang(Keyword.get(changed, :callback, MyApp.First), :fresh)
  end
  def pure do
    opts = [callback: MyApp.First, callback: MyApp.First, retries: 1, label: MyApp.First]
    start(Keyword.fetch!(opts, :callback), :pure)
  end
  def display do
    opts = Keyword.put(first(), :callback, MyApp.Second)
    IO.inspect(Keyword.fetch!(opts, :callback))
  end
  def unknown do
    opts = Keyword.put(first(), :callback, String.to_atom(System.get_env("MOD", "Elixir.MyApp.First")))
    start(Keyword.fetch!(opts, :callback), :unknown)
  end
  def invalid do
    opts = Keyword.put(first(), :callback, 7)
    start(Keyword.fetch!(opts, :callback), :invalid)
  end
  def direct do
    opts = Keyword.put(first(), :callback, MyApp.Second)
    {:ok, pid} = GenServer.start(Keyword.fetch!(opts, :callback), :direct)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def multiple do
    callback = if System.get_env("KEY") == "next", do: MyApp.Second, else: MyApp.First
    opts = Keyword.put(first(), :callback, callback)
    start(Keyword.fetch!(opts, :callback), :multiple)
  end
end
EX
cat >"$config" <<'EX'
import Config
config :my_app, :options, callback: Missing.Old, next: MyApp.Second, retries: 3, label: MyApp.First
EX
echo '{:second, :local}' >expected-state
check_bound_callback local '[[25,44,"Elixir.MyApp.Second"]]'
printf '{:second, :saved}\n{:first, :fresh}\n' >expected-state
check_bound_callback saved_local '[[29,44,"Elixir.MyApp.Second"],[31,44,"Elixir.MyApp.First"]]'
echo '{:first, :pure}' >expected-state
check_bound_callback pure '[[36,23,"Elixir.MyApp.First"]]'
echo 'MyApp.Second' >expected-state
check_bound_callback display '[]'
echo '{:second, :direct}' >expected-state
check_bound_callback direct '[[52,44,"Elixir.MyApp.Second"]]'
echo 'error[EXN-GENSERVER]: GenServer needs a literal callback module' >expected
reject_callback unknown
reject_callback invalid
echo '{:first, :multiple}' >expected-state
check_bound_callback multiple '[[58,56,"Elixir.MyApp.Second"],[58,76,"Elixir.MyApp.First"]]'
echo '{:second, :multiple}' >expected-state
for workers in 1 2 4; do
  env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" KEY=next \
    callback-multiple/target/debug/exnative-application >actual 2>stderr
  test ! -s stderr
  diff -u expected-state actual
done

# Select from a finite set of keys. The fallback runs for its effect
# even when both keys are present. An equal label stays ordinary data.
sed -i '$d' "$source"
cat >>"$source" <<'EX'
  def chosen do
    opts = [callback: MyApp.First, next: MyApp.Second, label: MyApp.First, retries: 3]
    key = if System.get_env("KEY") == "next", do: :next, else: :callback
    start(Keyword.fetch!(opts, key), :chosen)
    erlang(Keyword.get(opts, key, IO.inspect(MyApp.First)), :chosen_get)
  end
  def unsafe_choice do
    opts = [callback: MyApp.First, next: 7, label: MyApp.First]
    key = if System.get_env("KEY") == "next", do: :next, else: :callback
    start(Keyword.fetch!(opts, key), :unsafe_choice)
  end
  def changed_choice do
    opts = [callback: MyApp.First, next: MyApp.Second, label: MyApp.First, retries: 3]
    changed = Keyword.put(opts, :callback, MyApp.Second)
    key = if System.get_env("KEY") == "next", do: :next, else: :callback
    start(Keyword.fetch!(changed, key), :changed_choice)
  end
end
EX
printf '{:first, :chosen}\nMyApp.First\n{:first, :chosen_get}\n' >expected-state
check_bound_callback chosen '[[63,23,"Elixir.MyApp.First"],[63,42,"Elixir.MyApp.Second"]]'
printf '{:second, :chosen}\nMyApp.First\n{:second, :chosen_get}\n' >expected-state
for workers in 1 2 4; do
  env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" KEY=next \
    callback-chosen/target/debug/exnative-application >actual 2>stderr
  test ! -s stderr
  diff -u expected-state actual
done
echo 'error[EXN-GENSERVER]: GenServer needs a literal callback module' >expected
reject_callback unsafe_choice
echo '{:second, :changed_choice}' >expected-state
check_bound_callback changed_choice '[[74,42,"Elixir.MyApp.Second"],[75,44,"Elixir.MyApp.Second"]]'

# A local change to retries must keep the callback in the list read
# at that point, even if the application setting changes later.
sed -i '/^  def chosen do$/,$d' "$source"
cat >>"$source" <<'EX'
  def base_only do
    opts = Keyword.put(first(), :retries, 2)
    start(Keyword.fetch!(opts, :callback), :base_only)
  end
  def updated do
    Application.put_env(:my_app, :options, callback: MyApp.Second, label: MyApp.First, retries: 3)
    opts = Keyword.put(first(), :retries, 2)
    start(Keyword.fetch!(opts, :callback), :updated)
  end
  def same do
    callback = if System.get_env("KEY") == "next", do: MyApp.First, else: MyApp.First
    opts = Keyword.put(first(), :callback, callback)
    start(Keyword.fetch!(opts, :callback), :same)
  end
  def stale do
    opts = Keyword.put(first(), :retries, 2)
    Application.put_env(:my_app, :options, callback: MyApp.Second)
    start(Keyword.fetch!(opts, :callback), :stale)
  end
  def unbounded do
    Application.put_env(:my_app, :options, callback: String.to_atom(System.get_env("MOD", "Elixir.MyApp.First")), retries: 4)
    opts = Keyword.put(first(), :retries, 2)
    start(Keyword.fetch!(opts, :callback), :unbounded)
  end
  def replaced_twice do
    opts = Keyword.put(first(), :callback, MyApp.First)
    changed = Keyword.put(opts, :retries, 2)
    start(Keyword.fetch!(changed, :callback), :twice)
  end
end
EX
echo '{:first, :twice}' >expected-state
check_bound_callback replaced_twice '[[87,44,"Elixir.MyApp.First"]]'
echo '{:first, :same}' >expected-state
check_bound_callback same '[[72,56,"Elixir.MyApp.First"],[72,75,"Elixir.MyApp.First"]]'
echo '{:second, :updated}' >expected-state
check_bound_callback updated '[[67,54,"Elixir.MyApp.Second"]]'
sed 's/MyApp.Handler/Missing.Old/g;s/:handler)/:options, key path [:callback])/' expected-config-error >expected
reject_callback base_only
reject_callback stale
sed -i 's/callback: Missing.Old/callback: MyApp.First/' "$config"
echo '{:first, :base_only}' >expected-state
check_bound_callback base_only '[[2,37,"Elixir.MyApp.First"]]'
sed 's|config/runtime.exs|An application write|;s/:directory)/:options, key path [:callback])/' expected-unbounded-directory >expected
reject_callback unbounded

# Required lookups can select a finite subset of a mixed map. Only
# successful lookups can reach the callback, and a missing key raises.
sed -i '/^  def first, do: Application.fetch_env!/,$d' "$source"
cat >>"$source" <<'EX'
  def chosen_map do
    key = if System.get_env("KEY") == "next", do: :next, else: :callback
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), key), :chosen)
    erlang(:erlang.map_get(key, Application.fetch_env!(:my_app, :map)), :erlang)
  end
  def mixed_key do
    key = if System.get_env("KEY") == "next", do: :retries, else: :callback
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), key), :unsafe)
  end
  def skipped do
    key = if System.get_env("KEY") == "next", do: :next, else: :callback
    IO.inspect(Map.fetch!(Application.fetch_env!(:my_app, :map), key))
  end
  def missing_key do
    key = if System.get_env("KEY") == "next", do: :absent, else: :callback
    try do
      start(:maps.get(key, Application.fetch_env!(:my_app, :map)), :present)
    rescue
      KeyError -> IO.inspect(:missing)
    end
  end
end
EX
cat >"$config" <<'EX'
import Config
config :my_app, :map, %{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First}
EX
printf '{:first, :chosen}\n{:first, :erlang}\n' >expected-state
check_bound_callback chosen_map '[[2,35,"Elixir.MyApp.First"],[2,54,"Elixir.MyApp.Second"]]'
echo '{:first, :present}' >expected-state
check_bound_callback missing_key '[[2,35,"Elixir.MyApp.First"]]'
for entry in chosen_map missing_key; do
  if [[ $entry == chosen_map ]]; then
    printf '{:second, :chosen}\n{:second, :erlang}\n' >expected-state
  else
    echo ':missing' >expected-state
  fi
  for workers in 1 2 4; do
    env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" KEY=next \
      "callback-$entry/target/debug/exnative-application" >actual 2>stderr
    test ! -s stderr
    diff -u expected-state actual
  done
done
echo 'error[EXN-GENSERVER]: GenServer needs a literal callback module' >expected
reject_callback mixed_key
sed -i 's/next: MyApp.Second/next: Missing.Alt/' "$config"
sed 's/MyApp.Handler/Missing.Alt/g;s/:handler)/:map, key path [:next])/' expected-config-error >expected
reject_callback chosen_map
exn explain-reachability callback-options --entry MyApp.skipped/0 --actor |
  jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument)] == []'

# A saved map may still supply the original callback after a write.
# When its only use is the update, the old callback is unreachable.
sed -i '$d' "$source"
cat >>"$source" <<'EX'
  def mapped do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, MyApp.Second))
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :callback), :mapped)
  end
  def inline do
    Application.put_env(:my_app, :map, Map.put(Application.fetch_env!(:my_app, :map), :callback, MyApp.Second))
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :callback), :inline)
  end
  def retained_map do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, MyApp.Second))
    start(Map.fetch!(opts, :callback), :retained)
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :callback), :after)
  end
  def unrelated_map do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :label, MyApp.Second))
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :callback), :unrelated)
  end
end
EX
sed -i 's/next: Missing.Alt/next: MyApp.Second/;s/callback: MyApp.First/callback: Missing.Old/' "$config"
echo '{:second, :mapped}' >expected-state
check_bound_callback mapped '[[46,65,"Elixir.MyApp.Second"]]'
echo '{:second, :inline}' >expected-state
check_bound_callback inline '[[50,98,"Elixir.MyApp.Second"]]'
sed 's/MyApp.Handler/Missing.Old/g;s/:handler)/:map, key path [:callback])/' expected-config-error >expected
reject_callback retained_map
reject_callback unrelated_map
sed -i 's/callback: Missing.Old/callback: MyApp.First/' "$config"
printf '{:first, :retained}\n{:second, :after}\n' >expected-state
check_bound_callback retained_map '[[2,35,"Elixir.MyApp.First"],[55,65,"Elixir.MyApp.Second"]]'
echo '{:first, :unrelated}' >expected-state
check_bound_callback unrelated_map '[[2,35,"Elixir.MyApp.First"]]'

source "$(dirname "${BASH_SOURCE[0]}")/independent-callback-maps.sh"
