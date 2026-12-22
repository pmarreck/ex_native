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
