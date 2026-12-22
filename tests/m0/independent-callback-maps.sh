# The map stored through a binding and the local Map.put result both
# select the new callback, even if the old one could never start.
sed -i '/^  def chosen_map do$/,$d' "$source"
cat >>"$source" <<'EX'
  def computed do
    key = if System.get_env("KEY") == "next", do: :next, else: :callback
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, MyApp.Second))
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), key), :computed)
  end
  def assigned do
    opts = Application.fetch_env!(:my_app, :map)
    update = Map.put(opts, :callback, MyApp.Second)
    Application.put_env(:my_app, :map, update)
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :callback), :assigned)
  end
  def with_default do
    key = if System.get_env("KEY") == "next", do: :next, else: :callback
    opts = Application.fetch_env!(:my_app, :map)
    start(Map.get(opts, key, MyApp.First), :with_default)
  end
  def local_choice do
    key = if System.get_env("KEY") == "next", do: :next, else: :callback
    opts = Application.fetch_env!(:my_app, :map)
    start(Map.fetch!(Map.put(opts, :callback, MyApp.Second), key), :local_choice)
  end
end
EX
sed -i 's/callback: MyApp.First/callback: Missing.Old/' "$config"
echo '{:second, :assigned}' >expected-state
check_bound_callback assigned '[[31,39,"Elixir.MyApp.Second"]]'
echo '{:second, :computed}' >expected-state
check_bound_callback computed '[[2,54,"Elixir.MyApp.Second"],[26,65,"Elixir.MyApp.Second"]]'
echo '{:second, :local_choice}' >expected-state
check_bound_callback local_choice '[[2,54,"Elixir.MyApp.Second"],[43,47,"Elixir.MyApp.Second"]]'
sed -i 's/callback: Missing.Old/callback: MyApp.First/' "$config"
echo '{:first, :with_default}' >expected-state
check_bound_callback with_default '[[2,35,"Elixir.MyApp.First"],[2,54,"Elixir.MyApp.Second"]]'
for entry in computed local_choice with_default; do
  echo "{:second, :$entry}" >expected-state
  for workers in 1 2 4; do
    env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" KEY=next \
      "callback-$entry/target/debug/exnative-application" >actual 2>stderr
    test ! -s stderr
    diff -u expected-state actual
  done
done

# An unknown key can update the callback or leave the original intact.
# Keep both alternatives, including the exact aliases of saved reads.
sed -i '/^  def computed do$/,$d' "$source"
cat >>"$source" <<'EX'
  def variable_key do
    key = String.to_atom(System.get_env("KEY", "callback"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, key, MyApp.Second))
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :callback), :variable_key)
  end
  def numeric do
    key = String.to_atom(System.get_env("KEY", "callback"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, key, 42))
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :callback), :numeric)
  end
  def unfixed do
    key = String.to_atom(System.get_env("KEY", "callback"))
    value = String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, key, value))
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :callback), :unfixed)
  end
  def mixed do
    key = String.to_atom(System.get_env("KEY", "callback"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, key, MyApp.Second))
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :retries), :mixed)
  end
  def saved_after do
    opts = Application.fetch_env!(:my_app, :map)
    update = Map.put(opts, :callback, MyApp.Second)
    Application.put_env(:my_app, :map, update)
    start(Map.fetch!(opts, :callback), :original)
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :callback), :updated)
  end
  def dynamic do
    value = String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, value))
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :callback), :dynamic)
  end
end
EX
sed -i 's/callback: MyApp.First/callback: Missing.Old/' "$config"
sed 's/MyApp.Handler/Missing.Old/g;s/:handler)/:map, key path [:callback])/' expected-config-error >expected
reject_callback variable_key
reject_callback saved_after
sed -i 's/callback: Missing.Old/callback: MyApp.First/' "$config"
echo '{:second, :variable_key}' >expected-state
check_bound_callback variable_key '[[2,35,"Elixir.MyApp.First"],[26,59,"Elixir.MyApp.Second"]]'
echo '{:first, :variable_key}' >expected-state
entry=variable_key
for workers in 1 2 4; do
  env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" KEY=next \
    "callback-$entry/target/debug/exnative-application" >actual 2>stderr
  test ! -s stderr
  diff -u expected-state actual
done
printf '{:first, :original}\n{:second, :updated}\n' >expected-state
check_bound_callback saved_after '[[2,35,"Elixir.MyApp.First"],[50,39,"Elixir.MyApp.Second"]]'
echo 'error[EXN-GENSERVER]: GenServer needs a literal callback module' >expected
reject_callback mixed
reject_callback numeric
sed 's|config/runtime.exs|An application write|;s/:directory)/:map, key path [:callback])/' expected-unbounded-directory >expected
reject_callback dynamic
reject_callback unfixed

# A field read from the latest map can survive a sibling update. A
# field read from an earlier snapshot can bypass an intervening write.
sed -i '/^  def variable_key do$/,$d' "$source"
cat >>"$source" <<'EX'
  def replaced do
    opts = Application.fetch_env!(:my_app, :map)
    first = Map.put(opts, :callback, Missing.Intermediate)
    Application.put_env(:my_app, :map, first)
    later = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(later, :callback, MyApp.Second))
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :callback), :replaced)
  end
  def sibling do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, MyApp.Second))
    later = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(later, :label, Missing.Label))
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :callback), :sibling)
  end
  def overwritten do
    value = String.to_atom(System.get_env("MOD", "Elixir.MyApp.First"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, value))
    later = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(later, :callback, MyApp.Second))
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :callback), :overwritten)
  end
  def previous do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, MyApp.Second))
    later = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(later, :callback, MyApp.First))
    start(Map.fetch!(later, :callback), :previous)
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :callback), :final)
  end
  def retained_before do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, Missing.Intermediate))
    later = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(later, :callback, MyApp.Second))
    start(Map.fetch!(later, :callback), :retained)
  end
  def snapshot do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, Missing.Stale))
    Application.put_env(:my_app, :map, Map.put(opts, :label, Missing.Label))
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :callback), :snapshot)
  end
end
EX
sed -i 's/callback: MyApp.First/callback: Missing.Old/' "$config"
echo '{:second, :replaced}' >expected-state
check_bound_callback replaced '[[28,66,"Elixir.MyApp.Second"]]'
echo '{:second, :sibling}' >expected-state
check_bound_callback sibling '[[33,65,"Elixir.MyApp.Second"]]'
echo '{:second, :overwritten}' >expected-state
check_bound_callback overwritten '[[43,66,"Elixir.MyApp.Second"]]'
printf '{:second, :previous}\n{:first, :final}\n' >expected-state
check_bound_callback previous '[[48,65,"Elixir.MyApp.Second"],[50,66,"Elixir.MyApp.First"]]'
sed 's/MyApp.Handler/Missing.Old/g;s/:handler)/:map, key path [:callback])/' expected-config-error >expected
reject_callback snapshot
sed -i 's/callback: Missing.Old/callback: MyApp.First/' "$config"
echo '{:first, :snapshot}' >expected-state
check_bound_callback snapshot '[[2,35,"Elixir.MyApp.First"]]'
sed 's/MyApp.Handler/Missing.Intermediate/g;s/:handler)/:map, key path [:callback])/' expected-config-error >expected
reject_callback retained_before

# A local binding or helper can hold a Map.put result until the store.
# A computed key can also leave the previous callback in place.
sed -i '/^  def replaced do$/,$d' "$source"
cat >>"$source" <<'EX'
  def dynamic_key do
    key = String.to_atom(System.get_env("KEY", "callback"))
    opts = Application.fetch_env!(:my_app, :map)
    next = Map.put(opts, key, MyApp.Second)
    Application.put_env(:my_app, :map, next)
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :callback), :dynamic_key)
  end
  def finite_key do
    key = if System.get_env("KEY") == "next", do: :next, else: :callback
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, key, MyApp.Second))
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :callback), :finite_key)
  end
  defp write(map), do: Application.put_env(:my_app, :map, map)
  def forwarded_map do
    key = String.to_atom(System.get_env("KEY", "callback"))
    opts = Application.fetch_env!(:my_app, :map)
    next = Map.put(opts, key, MyApp.Second)
    write(next)
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :callback), :forwarded_map)
  end
  def saved_unbounded do
    key = String.to_atom(System.get_env("KEY", "callback"))
    value = String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second"))
    opts = Application.fetch_env!(:my_app, :map)
    next = Map.put(opts, key, value)
    Application.put_env(:my_app, :map, next)
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :callback), :saved_unbounded)
  end
end
EX
sed -i 's/callback: MyApp.First/callback: Missing.Old/' "$config"
sed 's/MyApp.Handler/Missing.Old/g;s/:handler)/:map, key path [:callback])/' expected-config-error >expected
reject_callback dynamic_key
reject_callback finite_key
reject_callback forwarded_map
sed -i 's/callback: Missing.Old/callback: MyApp.First/' "$config"
echo '{:second, :dynamic_key}' >expected-state
check_bound_callback dynamic_key '[[2,35,"Elixir.MyApp.First"],[26,31,"Elixir.MyApp.Second"]]'
echo '{:second, :finite_key}' >expected-state
check_bound_callback finite_key '[[2,35,"Elixir.MyApp.First"],[33,59,"Elixir.MyApp.Second"]]'
echo '{:second, :forwarded_map}' >expected-state
check_bound_callback forwarded_map '[[2,35,"Elixir.MyApp.First"],[40,31,"Elixir.MyApp.Second"]]'
for entry in dynamic_key finite_key forwarded_map; do
  echo "{:first, :$entry}" >expected-state
  for workers in 1 2 4; do
    env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" KEY=next \
      "callback-$entry/target/debug/exnative-application" >actual 2>stderr
    test ! -s stderr
    diff -u expected-state actual
  done
done
sed 's|config/runtime.exs|An application write|;s/:directory)/:map, key path [:callback])/' expected-unbounded-directory >expected
reject_callback saved_unbounded

# Required and optional map projections should identify the selected
# setting. A fallback is a module source only when its key can be absent.
sed -i '/^  def dynamic_key do$/,$d' "$source"
cat >>"$source" <<'EX'
  def fallback do
    opts = Application.fetch_env!(:my_app, :map)
    key = if System.get_env("KEY") == "next", do: :unknown, else: :callback
    start(Map.get(opts, key, MyApp.Second), :fallback)
  end
  def known do
    opts = Application.fetch_env!(:my_app, :map)
    key = if System.get_env("KEY") == "next", do: :next, else: :callback
    start(Map.get(opts, key, Missing.Fallback), :known)
  end
  def unrestricted do
    value = String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, value))
    start(Map.get(Application.fetch_env!(:my_app, :map), :callback, MyApp.First), :unrestricted)
  end
  def computed do
    key = if System.get_env("KEY") == "next", do: :next, else: :callback
    value = String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, value))
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), key), :computed)
  end
  def data do
    value = String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :label, value))
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :callback), :data)
  end
  def erl_fallback do
    opts = Application.fetch_env!(:my_app, :map)
    key = if System.get_env("KEY") == "next", do: :unknown, else: :callback
    start(:maps.get(key, opts, MyApp.Second), :erl_fallback)
  end
  def erl_known do
    opts = Application.fetch_env!(:my_app, :map)
    key = if System.get_env("KEY") == "next", do: :next, else: :callback
    start(:maps.get(key, opts, Missing.Fallback), :erl_known)
  end
  def erl_unrestricted do
    value = String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, value))
    start(:maps.get(:callback, Application.fetch_env!(:my_app, :map), MyApp.First), :unrestricted)
  end
  def erl_computed do
    key = if System.get_env("KEY") == "next", do: :next, else: :callback
    value = String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, value))
    start(:erlang.map_get(key, Application.fetch_env!(:my_app, :map)), :computed)
  end
end
EX
sed 's|config/runtime.exs|An application write|;s/:directory)/:map, key path [:callback])/' expected-unbounded-directory >expected
reject_callback unrestricted
reject_callback computed
reject_callback erl_unrestricted
reject_callback erl_computed
echo '{:first, :data}' >expected-state
check_bound_callback data '[[2,35,"Elixir.MyApp.First"]]'
echo '{:first, :fallback}' >expected-state
check_bound_callback fallback '[[2,35,"Elixir.MyApp.First"],[26,30,"Elixir.MyApp.Second"]]'
echo '{:first, :known}' >expected-state
check_bound_callback known '[[2,35,"Elixir.MyApp.First"],[2,54,"Elixir.MyApp.Second"]]'
echo '{:first, :erl_fallback}' >expected-state
check_bound_callback erl_fallback '[[2,35,"Elixir.MyApp.First"],[55,32,"Elixir.MyApp.Second"]]'
echo '{:first, :erl_known}' >expected-state
check_bound_callback erl_known '[[2,35,"Elixir.MyApp.First"],[2,54,"Elixir.MyApp.Second"]]'
for entry in fallback known erl_fallback erl_known; do
  echo "{:second, :$entry}" >expected-state
  for workers in 1 2 4; do
    env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" KEY=next \
      "callback-$entry/target/debug/exnative-application" >actual 2>stderr
    test ! -s stderr
    diff -u expected-state actual
  done
done

# Saved defaults and replacements that remove a key can supply callbacks.
# A write to a sibling leaves the selected module and its origin intact.
sed -i '/^  def fallback do$/,$d' "$source"
cat >>"$source" <<'EX'
  def only_sibling do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :label, Missing.X))
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :callback), :sibling)
  end
  def removed do
    Application.put_env(:my_app, :map, %{label: :x})
    start(Map.get(Application.fetch_env!(:my_app, :map), :callback, MyApp.Second), :removed)
  end
  def removed_erl do
    Application.put_env(:my_app, :map, %{label: :x})
    start(:maps.get(:callback, Application.fetch_env!(:my_app, :map), MyApp.Second), :removed_erl)
  end
  def removed_bad do
    Application.put_env(:my_app, :map, %{label: :x})
    mod = Map.get(Application.fetch_env!(:my_app, :map), :callback, Missing.Fallback)
    case GenServer.start(mod, :removed_bad) do
      {:error, {:undef, _}} -> IO.inspect(:undefined_initializer)
      _ -> IO.inspect(:unexpected)
    end
  end
  def saved_default do
    key = if System.get_env("KEY") == "next", do: :unknown, else: :callback
    opts = Application.fetch_env!(:my_app, :map)
    fb = MyApp.Second
    start(:maps.get(key, opts, fb), :saved_default)
  end
  def number do
    key = if System.get_env("KEY") == "next", do: :next, else: :callback
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, 42))
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), key), :number)
  end
end
EX
sed -i 's/callback: MyApp.First/callback: Missing.Old/' "$config"
sed 's/MyApp.Handler/Missing.Old/g;s/:handler)/:map, key path [:callback])/' expected-config-error >expected
reject_callback only_sibling
echo '{:second, :removed}' >expected-state
check_bound_callback removed '[[30,69,"Elixir.MyApp.Second"]]'
echo '{:second, :removed_erl}' >expected-state
check_bound_callback removed_erl '[[34,71,"Elixir.MyApp.Second"]]'
sed -i 's/callback: Missing.Old/callback: MyApp.First/' "$config"
echo 'error[EXN-GENSERVER]: GenServer needs a literal callback module' >expected
reject_callback number
echo '{:first, :sibling}' >expected-state
check_bound_callback only_sibling '[[2,35,"Elixir.MyApp.First"]]'
echo ':undefined_initializer' >expected-state
check_bound_callback removed_bad '[[38,69,"Elixir.Missing.Fallback"]]'
echo '{:first, :saved_default}' >expected-state
check_bound_callback saved_default '[[2,35,"Elixir.MyApp.First"],[47,10,"Elixir.MyApp.Second"]]'
entry=saved_default
echo '{:second, :saved_default}' >expected-state
for workers in 1 2 4; do
  env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" KEY=next \
    "callback-$entry/target/debug/exnative-application" >actual 2>stderr
  test ! -s stderr
  diff -u expected-state actual
done

# A key added after startup can supply a callback. Only a conditional
# insertion leaves the caller's fallback reachable in these examples.
sed -i '/^  def only_sibling do$/,$d' "$source"
cat >>"$source" <<'EX'
  def absent do
    mod = String.to_atom(System.get_env("MOD", "Elixir.MyApp.First"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :new, mod))
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :absent)
  end
  def present do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :new, MyApp.First))
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, Missing.Fallback), :present)
  end
  def absent_req do
    mod = String.to_atom(System.get_env("MOD", "Elixir.MyApp.First"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :new, mod))
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :new), :absent_req)
  end
  def newly_missing do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :new, Missing.New))
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :newly_missing)
  end
  def whole do
    mod = String.to_atom(System.get_env("MOD", "Elixir.MyApp.First"))
    Application.put_env(:my_app, :map, %{new: mod, counter: 1})
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :whole)
  end
  def optional do
    mod = String.to_atom(System.get_env("MOD", "Elixir.MyApp.First"))
    opts = Application.fetch_env!(:my_app, :map)
    key = if System.get_env("KEY") == "next", do: :new, else: :callback
    Application.put_env(:my_app, :map, Map.put(opts, :callback, mod))
    start(Map.get(Application.fetch_env!(:my_app, :map), key, MyApp.Second), :optional)
  end
  def added_req do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :new, MyApp.First))
    start(Map.fetch!(Application.fetch_env!(:my_app, :map), :new), :added_req)
  end
  def addition do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :new, MyApp.First))
    start(:maps.get(:new, Application.fetch_env!(:my_app, :map), MyApp.Second), :addition)
  end
  def optional_write do
    opts = Application.fetch_env!(:my_app, :map)
    if System.get_env("KEY") == "next" do
      Application.put_env(:my_app, :map, Map.put(opts, :new, MyApp.First))
    else
      :ok
    end
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :optional_write)
  end
  def added_number do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :new, 42))
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :added_number)
  end
  def wildcard do
    mod = String.to_atom(System.get_env("MOD", "Elixir.MyApp.First"))
    opts = Application.fetch_env!(:my_app, :map)
    key = String.to_atom(System.get_env("KEY", "callback"))
    Application.put_env(:my_app, :map, Map.put(opts, :callback, mod))
    start(Map.get(Application.fetch_env!(:my_app, :map), key, MyApp.Second), :wildcard)
  end
  def unknown_write do
    mod = String.to_atom(System.get_env("MOD", "Elixir.MyApp.First"))
    opts = Application.fetch_env!(:my_app, :map)
    key = String.to_atom(System.get_env("KEY", "callback"))
    Application.put_env(:my_app, :map, Map.put(opts, key, mod))
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :unknown_write)
  end
end
EX
sed 's|config/runtime.exs|An application write|;s/:directory)/:map, key path [:new])/' expected-unbounded-directory >expected
reject_callback absent
reject_callback absent_req
reject_callback whole
reject_callback unknown_write
sed 's|config/runtime.exs|An application write|;s/:directory)/:map, key path [:callback])/' expected-unbounded-directory >expected
reject_callback optional
reject_callback wildcard
sed 's/MyApp.Handler/Missing.New/g;s/:handler)/:map, key path [:new])/' expected-config-error >expected
reject_callback newly_missing
echo 'error[EXN-GENSERVER]: GenServer needs a literal callback module' >expected
reject_callback added_number
echo '{:first, :present}' >expected-state
check_bound_callback present '[[31,60,"Elixir.MyApp.First"]]'
echo '{:first, :added_req}' >expected-state
check_bound_callback added_req '[[59,60,"Elixir.MyApp.First"]]'
echo '{:first, :addition}' >expected-state
check_bound_callback addition '[[64,60,"Elixir.MyApp.First"]]'
echo '{:second, :optional_write}' >expected-state
check_bound_callback optional_write '[[70,62,"Elixir.MyApp.First"],[74,64,"Elixir.MyApp.Second"]]'
entry=optional_write
echo '{:first, :optional_write}' >expected-state
for workers in 1 2 4; do
  env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" KEY=next \
    "callback-$entry/target/debug/exnative-application" >actual 2>stderr
  test ! -s stderr
  diff -u expected-state actual
done

source "$(dirname "${BASH_SOURCE[0]}")/independent-callback-insertions.sh"
