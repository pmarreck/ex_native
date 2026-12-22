# Start from the map fixture's two callback modules and dispatch helpers.
# A runtime key can supply a field absent at startup or miss it entirely.
sed -i '/^  def absent do$/,$d' "$source"
cat >>"$source" <<'EX'
  def dynamic_add do
    opts = Application.fetch_env!(:my_app, :map)
    key = String.to_atom(System.get_env("KEY", "new"))
    Application.put_env(:my_app, :map, Map.put(opts, key, MyApp.First))
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :dynamic_add)
  end
  def saved_add do
    opts = Application.fetch_env!(:my_app, :map)
    key = String.to_atom(System.get_env("KEY", "new"))
    updated = Map.put(opts, key, MyApp.First)
    Application.put_env(:my_app, :map, updated)
    start(:maps.get(:new, Application.fetch_env!(:my_app, :map), MyApp.Second), :saved_add)
  end
  def finite_add do
    opts = Application.fetch_env!(:my_app, :map)
    key = if System.get_env("KEY") == "next", do: :next, else: :new
    Application.put_env(:my_app, :map, Map.put(opts, key, MyApp.First))
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :finite_add)
  end
  def bad_add do
    key = String.to_atom(System.get_env("KEY", "new"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, key, Missing.New))
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :bad_add)
  end
  def saved_unknown do
    opts = Application.fetch_env!(:my_app, :map)
    key = String.to_atom(System.get_env("KEY", "new"))
    value = String.to_atom(System.get_env("MOD", "Elixir.MyApp.First"))
    updated = Map.put(opts, key, value)
    Application.put_env(:my_app, :map, updated)
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :saved_unknown)
  end
  def mixed_add do
    opts = Application.fetch_env!(:my_app, :map)
    key = String.to_atom(System.get_env("KEY", "new"))
    Application.put_env(:my_app, :map, Map.put(opts, key, 12))
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :mixed_add)
  end
  def other_map do
    opts = %{new: 42}
    key = String.to_atom(System.get_env("KEY", "new"))
    Application.put_env(:my_app, :map, Map.put(opts, key, MyApp.First))
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :other_map)
  end
  def repeated do
    key = String.to_atom(System.get_env("KEY", "new"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, key, MyApp.First))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :label, Missing.Label))
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :repeated)
  end
  def later do
    key = String.to_atom(System.get_env("KEY", "new"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, key, MyApp.First))
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :later)
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :new, Missing.Late))
  end
  def maybe_number do
    key = String.to_atom(System.get_env("KEY", "new"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, key, MyApp.First))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :new, 42))
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :maybe_number)
  end
  def present_number do
    key = String.to_atom(System.get_env("KEY", "new"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, key, MyApp.First))
    start(Map.get(Application.fetch_env!(:my_app, :map), :retries, MyApp.Second), :present_number)
  end
  def dynamic_required do
    key = String.to_atom(System.get_env("KEY", "new"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, key, MyApp.First))
    start(:maps.get(:new, Application.fetch_env!(:my_app, :map)), :dynamic_required)
  end
  def prior_missing do
    key = String.to_atom(System.get_env("KEY", "new"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, key, Missing.New))
    saved = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(saved, :new, MyApp.First))
    start(Map.get(saved, :new, MyApp.Second), :prior_missing)
  end
  def late_missing do
    key = String.to_atom(System.get_env("KEY", "new"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, key, MyApp.First))
    saved = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(saved, :new, Missing.Late))
    start(Map.get(saved, :new, MyApp.Second), :late_missing)
  end
  def without_write do
    key = String.to_atom(System.get_env("KEY", "new"))
    opts = Application.fetch_env!(:my_app, :map)
    if System.get_env("KEY") == "next" do
      Application.put_env(:my_app, :map, Map.put(opts, key, MyApp.First))
    else
      Application.put_env(:my_app, :map, Map.put(opts, :new, Missing.New))
    end
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :without_write)
  end
  def reader do
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :reader)
  end
  def writer do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :new, Missing.New))
  end
  def late do
    reader()
    writer()
    reader()
  end
  def prior do
    reader()
    writer()
  end
  def around_insert do
    reader()
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :new, MyApp.First))
    reader()
  end
  def chained do
    opts = Application.fetch_env!(:my_app, :map)
    a = Map.put(opts, :new, Missing.New)
    Application.put_env(:my_app, :map, Map.put(a, :label, MyApp.First))
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :chained)
  end
  def cond_missing do
    opts = Application.fetch_env!(:my_app, :map)
    if System.get_env("KEY") == "next", do: Application.put_env(:my_app, :map, Map.put(opts, :new, MyApp.First)), else: :ok
    mod = Map.get(Application.fetch_env!(:my_app, :map), :new, Missing.Fallback)
    case GenServer.start(mod, :conditional) do
      {:error, {:undef, _}} -> IO.inspect(:undefined_initializer)
      {:ok, pid} ->
        IO.inspect(:sys.get_state(pid))
        GenServer.stop(pid)
      _ -> IO.inspect(:unexpected)
    end
  end
end
EX
sed 's|config/runtime.exs|An application write|;s/:directory)/:map, key path [:new])/' expected-unbounded-directory >expected
reject_callback saved_unknown
sed 's/MyApp.Handler/Missing.New/g;s/:handler)/:map, key path [:new])/' expected-config-error >expected
reject_callback bad_add
reject_callback late
reject_callback chained
reject_callback prior_missing
reject_callback without_write
echo 'error[EXN-GENSERVER]: GenServer needs a literal callback module' >expected
reject_callback mixed_add
reject_callback other_map
reject_callback maybe_number
reject_callback present_number
echo '{:first, :dynamic_add}' >expected-state
check_bound_callback dynamic_add '[[26,59,"Elixir.MyApp.First"],[27,64,"Elixir.MyApp.Second"]]'
echo '{:first, :saved_add}' >expected-state
check_bound_callback saved_add '[[32,34,"Elixir.MyApp.First"],[34,66,"Elixir.MyApp.Second"]]'
echo '{:first, :finite_add}' >expected-state
check_bound_callback finite_add '[[39,59,"Elixir.MyApp.First"],[40,64,"Elixir.MyApp.Second"]]'
echo '{:first, :repeated}' >expected-state
check_bound_callback repeated '[[71,59,"Elixir.MyApp.First"],[74,64,"Elixir.MyApp.Second"]]'
echo '{:first, :later}' >expected-state
check_bound_callback later '[[79,59,"Elixir.MyApp.First"],[80,64,"Elixir.MyApp.Second"]]'
echo '{:first, :dynamic_required}' >expected-state
check_bound_callback dynamic_required '[[101,59,"Elixir.MyApp.First"]]'
echo '{:first, :late_missing}' >expected-state
check_bound_callback late_missing '[[115,59,"Elixir.MyApp.First"],[118,32,"Elixir.MyApp.Second"]]'
echo '{:second, :reader}' >expected-state
check_bound_callback prior '[[131,64,"Elixir.MyApp.Second"]]'
echo '{:first, :reader}' >>expected-state
check_bound_callback around_insert '[[131,64,"Elixir.MyApp.Second"],[149,60,"Elixir.MyApp.First"]]'
echo ':undefined_initializer' >expected-state
check_bound_callback cond_missing '[[160,100,"Elixir.MyApp.First"],[161,64,"Elixir.Missing.Fallback"]]'
entry=cond_missing
echo '{:first, :conditional}' >expected-state
for workers in 1 2 4; do
  env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" KEY=next \
    "callback-$entry/target/debug/exnative-application" >actual 2>stderr
  test ! -s stderr
  diff -u expected-state actual
done
for entry in dynamic_add saved_add finite_add repeated later late_missing; do
  echo "{:second, :$entry}" >expected-state
  for workers in 1 2 4; do
    env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" KEY=next \
      "callback-$entry/target/debug/exnative-application" >actual 2>stderr
    test ! -s stderr
    diff -u expected-state actual
  done
done

# Writes after the final read and writes already replaced do not
# supply the callback. A saved map still sees an earlier store.
sed -i '/^  def dynamic_add do$/,$d' "$source"
cat >>"$source" <<'EX'
  def late_only do
    opts = Application.fetch_env!(:my_app, :map)
    start(Map.get(opts, :new, MyApp.Second), :late_only)
    mod = String.to_atom(System.get_env("MOD", "Elixir.Missing.New"))
    Application.put_env(:my_app, :map, Map.put(opts, :new, mod))
  end
  def late_unbound do
    key = String.to_atom(System.get_env("KEY", "new"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, key, MyApp.First))
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :late_unbound)
    mod = String.to_atom(System.get_env("MOD", "Elixir.Missing.New"))
    Application.put_env(:my_app, :map, Map.put(opts, :new, mod))
  end
  def separate do
    opts = Application.fetch_env!(:my_app, :map)
    mod = String.to_atom(System.get_env("MOD", "Elixir.Missing.New"))
    Application.put_env(:my_app, :map, Map.put(opts, :new, mod))
    start(Map.get(Application.fetch_env!(:my_app, :map), :callback, MyApp.Second), :separate)
  end
  def suppressed do
    opts = Application.fetch_env!(:my_app, :map)
    mod = String.to_atom(System.get_env("MOD", "Elixir.Missing.New"))
    Application.put_env(:my_app, :map, Map.put(opts, :new, mod))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :new, MyApp.First))
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :suppressed)
  end
  def unsuppressed do
    opts = Application.fetch_env!(:my_app, :map)
    mod = String.to_atom(System.get_env("MOD", "Elixir.Missing.New"))
    Application.put_env(:my_app, :map, Map.put(opts, :new, mod))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :new, MyApp.First))
    start(Map.get(opts, :new, MyApp.Second), :unsuppressed)
  end
end
EX
sed 's|config/runtime.exs|An application write|;s/:directory)/:map, key path [:new])/' expected-unbounded-directory >expected
reject_callback unsuppressed
echo '{:second, :late_only}' >expected-state
check_bound_callback late_only '[[25,31,"Elixir.MyApp.Second"]]'
echo '{:first, :late_unbound}' >expected-state
check_bound_callback late_unbound '[[32,59,"Elixir.MyApp.First"],[33,64,"Elixir.MyApp.Second"]]'
echo '{:first, :separate}' >expected-state
check_bound_callback separate '[[2,35,"Elixir.MyApp.First"]]'
echo '{:first, :suppressed}' >expected-state
check_bound_callback suppressed '[[48,60,"Elixir.MyApp.First"]]'
entry=late_unbound
echo '{:second, :late_unbound}' >expected-state
for workers in 1 2 4; do
  env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" KEY=next \
    "callback-$entry/target/debug/exnative-application" >actual 2>stderr
  test ! -s stderr
  diff -u expected-state actual
done

# The same field can supply apply/3 in native and actor applications.
# Compare the source locations as well as both runtime outcomes.
cat >"$source" <<'EX'
defmodule MyApp.First do
  def run(label), do: {:first, label}
end
defmodule MyApp.Second do
  def run(label), do: {:second, label}
end
defmodule MyApp do
  def start(mod, label), do: IO.inspect(apply(mod, :run, [label]))
  def prior_missing do
    key = String.to_atom(System.get_env("KEY", "new"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, key, Missing.New))
    saved = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(saved, :new, MyApp.First))
    start(Map.get(saved, :new, MyApp.Second), :prior_missing)
  end
  def late_missing do
    key = String.to_atom(System.get_env("KEY", "new"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, key, MyApp.First))
    saved = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(saved, :new, Missing.Late))
    start(Map.get(saved, :new, MyApp.Second), :late_missing)
  end
  def late_unbound do
    key = String.to_atom(System.get_env("KEY", "new"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, key, MyApp.First))
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :late_unbound)
    mod = String.to_atom(System.get_env("MOD", "Elixir.Missing.New"))
    Application.put_env(:my_app, :map, Map.put(opts, :new, mod))
  end
  def numeric_choice do
    key = String.to_atom(System.get_env("KEY", "new"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, key, 42))
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :numeric_choice)
  rescue
    ArgumentError -> IO.inspect(:invalid_module)
  end
  def numeric_only do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :new, 42))
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :numeric_only)
  rescue
    ArgumentError -> IO.inspect(:invalid_module)
  end
  def observer do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :new, Missing.Rescued))
    IO.inspect(String.to_integer(System.get_env("NUM", "bad")))
    Application.put_env(:my_app, :map, Map.put(opts, :new, MyApp.First))
  rescue
    ArgumentError -> start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :rescued)
  end
  def observer_after do
    opts = Application.fetch_env!(:my_app, :map)
    try do
      Application.put_env(:my_app, :map, Map.put(opts, :new, Missing.Rescued))
      IO.inspect(String.to_integer(System.get_env("NUM", "bad")))
      Application.put_env(:my_app, :map, Map.put(opts, :new, MyApp.First))
    rescue
      ArgumentError -> :ok
    end
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :rescued)
  end
end
EX
for mode in native actor; do
  # An exception before the second store exposes the first value to
  # a read in the handler or in the code following the try.
  for entry in prior_missing observer observer_after; do
    case "$entry" in
      prior_missing) missing=Missing.New ;;
      observer|observer_after) missing=Missing.Rescued ;;
    esac
    sed "s/MyApp.Handler/$missing/g;s/:handler)/:map, key path [:new])/" expected-config-error >expected
    if exn check callback-options "--$mode" --entry "MyApp.$entry/0" --diagnostics json >stdout 2>stderr; then
      echo "accepted $missing in $entry on $mode" >&2
      exit 1
    fi
    tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
    diff -u expected actual
  done
  for entry in late_missing late_unbound numeric_choice numeric_only; do
    pkg="apply-insert-$entry-$mode"
    exn emit-rust callback-options "--$mode" --entry "MyApp.$entry/0" --out-dir "$pkg"
    case "$entry" in
      late_missing) sites='[[20,59,"Elixir.MyApp.First"],[23,32,"Elixir.MyApp.Second"]]' ;;
      late_unbound) sites='[[28,59,"Elixir.MyApp.First"],[29,64,"Elixir.MyApp.Second"]]' ;;
      numeric_choice) sites='[[37,64,"Elixir.MyApp.Second"]]' ;;
      numeric_only) sites='[]' ;;
    esac
    jq -e --argjson sites "$sites" '[.[] | select(.config_receiver or .receiver_argument) |
      [.line,.column,.atom]] | sort == $sites' "$pkg/source-aliases.json"
    build_independent_program "$pkg"
    for key in new next; do
      case "$entry-$key" in
        numeric_only-*|numeric_choice-new) echo ':invalid_module' ;;
        *-new) echo "{:first, :$entry}" ;;
        *-next) echo "{:second, :$entry}" ;;
      esac >expected-state
      for workers in 1 2 4; do
        env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" KEY="$key" \
          "$pkg/target/debug/exnative-application" >actual 2>stderr
        test ! -s stderr
        diff -u expected-state actual
      done
    done
  done
done

# A computed field can choose between an original field and one that
# only a write supplies. Distinguish matching atoms at different sites.
cat >"$source" <<'EX'
defmodule MyApp.First do
  def run(label), do: {:first, label}
end
defmodule MyApp.Second do
  def run(label), do: {:second, label}
end
defmodule MyApp do
  def start(mod, label), do: IO.inspect(apply(mod, :run, [label]))
  def mixed do
    key = String.to_atom(System.get_env("KEY", "new"))
    field = if System.get_env("FIELD", "new") == "new", do: :new, else: :next
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, key, MyApp.First))
    start(Map.get(Application.fetch_env!(:my_app, :map), field, MyApp.Second), :mixed)
  end
  def mixed_missing do
    key = String.to_atom(System.get_env("KEY", "new"))
    field = if System.get_env("FIELD", "new") == "new", do: :new, else: :next
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, key, Missing.New))
    start(Map.get(Application.fetch_env!(:my_app, :map), field, MyApp.Second), :mixed_missing)
  end
  def fixed_missing do
    field = if System.get_env("FIELD", "new") == "new", do: :new, else: :next
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :new, Missing.New))
    start(Map.get(Application.fetch_env!(:my_app, :map), field, MyApp.Second), :fixed_missing)
  end
  def fixed_present do
    field = if System.get_env("FIELD", "new") == "new", do: :new, else: :next
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :new, MyApp.First))
    start(Map.get(Application.fetch_env!(:my_app, :map), field, Missing.Unused), :fixed_present)
  end
  def mixed_unbound do
    key = String.to_atom(System.get_env("KEY", "new"))
    field = if System.get_env("FIELD", "new") == "new", do: :new, else: :next
    opts = Application.fetch_env!(:my_app, :map)
    mod = String.to_atom(System.get_env("MOD", "Elixir.MyApp.First"))
    Application.put_env(:my_app, :map, Map.put(opts, key, mod))
    start(Map.get(Application.fetch_env!(:my_app, :map), field, MyApp.Second), :mixed_unbound)
  end
  def partial do
    field = if System.get_env("FIELD", "new") == "new", do: :new, else: :other
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :new, MyApp.First))
    start(Map.get(Application.fetch_env!(:my_app, :map), field, MyApp.Second), :partial)
  end
end
EX
for mode in native actor; do
  for entry in mixed_missing fixed_missing mixed_unbound; do
    case "$entry" in
      mixed_missing) sed 's/MyApp.Handler/Missing.New/g;s/:handler)/:map, key path [:next])/' expected-config-error >expected ;;
      fixed_missing) sed 's/MyApp.Handler/Missing.New/g;s/:handler)/:map, key path [:new])/' expected-config-error >expected ;;
      mixed_unbound) sed 's|config/runtime.exs|An application write|;s/:directory)/:map, key path [:next])/' expected-unbounded-directory >expected ;;
    esac
    if exn check callback-options "--$mode" --entry "MyApp.$entry/0" --diagnostics json >stdout 2>stderr; then
      echo "accepted an invalid choice for $entry on $mode" >&2
      exit 1
    fi
    tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
    diff -u expected actual
  done
  for entry in mixed fixed_present partial; do
    pkg="apply-fields-$entry-$mode"
    exn emit-rust callback-options "--$mode" --entry "MyApp.$entry/0" --out-dir "$pkg"
    keys=(new)
    case "$entry" in
      mixed)
        sites='[[2,54,"Elixir.MyApp.Second"],[13,59,"Elixir.MyApp.First"],[14,65,"Elixir.MyApp.Second"]]'
        keys+=(next) ;;
      fixed_present) sites='[[2,54,"Elixir.MyApp.Second"],[32,60,"Elixir.MyApp.First"]]' ;;
      partial) sites='[[46,60,"Elixir.MyApp.First"],[47,65,"Elixir.MyApp.Second"]]' ;;
    esac
    jq -e --argjson sites "$sites" '[.[] | select(.config_receiver or .receiver_argument) |
      [.line,.column,.atom]] | sort == $sites' "$pkg/source-aliases.json"
    build_independent_program "$pkg"
    for key in "${keys[@]}"; do
      for field in new next; do
        if test "$key" = "$field"; then who=first; else who=second; fi
        echo "{:$who, :$entry}" >expected-state
        for workers in 1 2 4; do
          env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" KEY="$key" FIELD="$field" \
            "$pkg/target/debug/exnative-application" >actual 2>stderr
          test ! -s stderr
          diff -u expected-state actual
        done
      done
    done
  done
done

source "$(dirname "${BASH_SOURCE[0]}")/independent-callback-removals.sh"
