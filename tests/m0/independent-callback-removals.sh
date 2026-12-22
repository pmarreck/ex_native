# An update that preserves a field can itself be replaced. Trace the
# fallback to the read that selected it, including a saved snapshot.
cat >"$source" <<'EX'
defmodule MyApp.First do
  def run(label), do: {:first, label}
end
defmodule MyApp.Second do
  def run(label), do: {:second, label}
end
defmodule MyApp do
  def start(mod, label), do: IO.inspect(apply(mod, :run, [label]))
  def batch do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :other, 1))
    Application.put_all_env(my_app: [map: %{}])
    start(Map.get(Application.fetch_env!(:my_app, :map), :next, MyApp.First), :batch)
  end
  def deleted do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :other, 1))
    Application.delete_env(:my_app, :map)
    start(Map.get(Application.get_env(:my_app, :map, %{}), :next, MyApp.First), :deleted)
  end
  def unbounded do
    field = String.to_atom(System.get_env("FIELD", "other"))
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :new, MyApp.First))
    start(Map.get(Application.fetch_env!(:my_app, :map), field, MyApp.Second), :unbounded)
  end
  def saved do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :other, 1))
    Application.put_all_env(my_app: [map: %{}])
    start(Map.get(opts, :next, MyApp.First), :saved)
  end
  def before_and_after do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :other, 1))
    saved = Application.fetch_env!(:my_app, :map)
    Application.put_all_env(my_app: [map: %{}])
    start(Map.get(saved, :next, MyApp.First), :before)
    start(Map.get(Application.fetch_env!(:my_app, :map), :next, MyApp.First), :after)
  end
  def kept do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :other, 1))
    Application.put_all_env(my_app: [map: %{next: MyApp.First}])
    start(Map.get(Application.fetch_env!(:my_app, :map), :next, MyApp.Second), :kept)
  end
end
EX
for mode in native actor; do
  for entry in batch deleted unbounded saved before_and_after kept; do
    pkg="apply-removal-$entry-$mode"
    exn emit-rust callback-options "--$mode" --entry "MyApp.$entry/0" --out-dir "$pkg"
    fields=(other)
    case "$entry" in
      batch) sites='[[13,65,"Elixir.MyApp.First"]]' ;;
      deleted) sites='[[19,67,"Elixir.MyApp.First"]]' ;;
      unbounded)
        sites='[[2,35,"Elixir.MyApp.First"],[2,54,"Elixir.MyApp.Second"],[2,87,"Elixir.MyApp.First"],[24,60,"Elixir.MyApp.First"],[25,65,"Elixir.MyApp.Second"]]'
        fields+=(new next) ;;
      saved) sites='[[2,54,"Elixir.MyApp.Second"]]' ;;
      before_and_after) sites='[[2,54,"Elixir.MyApp.Second"],[39,65,"Elixir.MyApp.First"]]' ;;
      kept) sites='[[44,51,"Elixir.MyApp.First"]]' ;;
    esac
    jq -e --argjson sites "$sites" '[.[] | select(.config_receiver or .receiver_argument) |
      [.line,.column,.atom]] | sort == $sites' "$pkg/source-aliases.json"
    build_independent_program "$pkg"
    for field in "${fields[@]}"; do
      case "$entry-$field" in
        before_and_after-*) printf '{:second, :before}\n{:first, :after}\n' ;;
        saved-*|unbounded-other|unbounded-next) echo "{:second, :$entry}" ;;
        *) echo "{:first, :$entry}" ;;
      esac >expected-state
      for workers in 1 2 4; do
        env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" FIELD="$field" \
          "$pkg/target/debug/exnative-application" >actual 2>stderr
        test ! -s stderr
        diff -u expected-state actual
      done
    done
  done
done
# The saved map still reaches the original configured module.
sed -i 's/next: MyApp.Second/next: Missing.Old/' "$config"
sed 's/MyApp.Handler/Missing.Old/g;s/:handler)/:map, key path [:next])/' expected-config-error >expected
for mode in native actor; do
  for entry in saved before_and_after unbounded; do
    if exn check callback-options "--$mode" --entry "MyApp.$entry/0" --diagnostics json >stdout 2>stderr; then
      echo "accepted Missing.Old in $entry on $mode" >&2
      exit 1
    fi
    tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
    diff -u expected actual
  done
  for entry in batch deleted kept; do
    exn check callback-options "--$mode" --entry "MyApp.$entry/0"
  done
done

# An insertion after a saved read suppresses only the later fallback.
sed -i 's/next: Missing.Old/next: MyApp.Second/' "$config"
cat >"$source" <<'EX'
defmodule MyApp.First do
  def run(label), do: {:first, label}
end
defmodule MyApp.Second do
  def run(label), do: {:second, label}
end
defmodule MyApp do
  def start(mod, label), do: IO.inspect(apply(mod, :run, [label]))
  def add do
    saved = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(saved, :new, MyApp.First))
    start(Map.get(saved, :new, MyApp.Second), :before)
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :after)
  end
  def replace do
    saved = Application.fetch_env!(:my_app, :map)
    Application.put_all_env(my_app: [map: %{new: MyApp.First}])
    start(Map.get(saved, :new, MyApp.Second), :before)
    start(Map.get(Application.fetch_env!(:my_app, :map), :new, MyApp.Second), :after)
  end
  def restore do
    Application.put_all_env(my_app: [map: %{}])
    saved = Application.fetch_env!(:my_app, :map)
    Application.put_all_env(my_app: [map: %{next: MyApp.First}])
    start(Map.get(saved, :next, MyApp.Second), :before)
    start(Map.get(Application.fetch_env!(:my_app, :map), :next, MyApp.Second), :after)
  end
end
EX
printf '{:second, :before}\n{:first, :after}\n' >expected-state
for mode in native actor; do
  for entry in add replace restore; do
    pkg="apply-snapshot-$entry-$mode"
    exn emit-rust callback-options "--$mode" --entry "MyApp.$entry/0" --out-dir "$pkg"
    case "$entry" in
      add) sites='[[11,61,"Elixir.MyApp.First"],[12,32,"Elixir.MyApp.Second"]]' ;;
      replace) sites='[[17,50,"Elixir.MyApp.First"],[18,32,"Elixir.MyApp.Second"]]' ;;
      restore) sites='[[24,51,"Elixir.MyApp.First"],[25,33,"Elixir.MyApp.Second"]]' ;;
    esac
    jq -e --argjson sites "$sites" '[.[] | select(.config_receiver or .receiver_argument) |
      [.line,.column,.atom]] | sort == $sites' "$pkg/source-aliases.json"
    build_independent_program "$pkg"
    for workers in 1 2 4; do
      env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
        "$pkg/target/debug/exnative-application" >actual 2>stderr
      test ! -s stderr
      diff -u expected-state actual
    done
  done
done
sed -i 's/MyApp.First}/Missing.New}/g;s/:new, MyApp.First)/:new, Missing.New)/' "$source"
for mode in native actor; do
  for entry in add replace restore; do
    if test "$entry" = restore; then key=next; else key=new; fi
    sed "s/MyApp.Handler/Missing.New/g;s/:handler)/:map, key path [:$key])/" expected-config-error >expected
    if exn check callback-options "--$mode" --entry "MyApp.$entry/0" --diagnostics json >stdout 2>stderr; then
      echo "accepted Missing.New in $entry on $mode" >&2
      exit 1
    fi
    tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
    diff -u expected actual
  done
done

source "$(dirname "${BASH_SOURCE[0]}")/independent-registry-callbacks.sh"
