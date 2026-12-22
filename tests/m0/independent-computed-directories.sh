#!/usr/bin/env bash
# Startup may replace one field, leave another alone and optionally add
# a third. Only the selected names participate in directory dispatch.
set -euo pipefail
mkdir -p merged-address/{lib,config}
cp configured-handler/mix.exs merged-address/
config=merged-address/config/config.exs
boot=merged-address/config/runtime.exs
cat >"$config" <<'EX'
import Config
config :my_app, :options, directory: Missing.Replaced, label: MyApp.Directory
EX
cat >"$boot" <<'EX'
import Config
config :my_app, :options, directory: MyApp.Second
if System.get_env("ADD") == "yes" do
  config :my_app, :options, extra: MyApp.Second
else
  :ok
end
EX
cat >merged-address/lib/main.ex <<'EX'
defmodule MyApp.Directory do
  def whereis_name(key) do
    IO.inspect({:original, key})
    self()
  end
end
defmodule MyApp.Second do
  def whereis_name(key) do
    IO.inspect({:second, key})
    self()
  end
end
defmodule MyApp do
  def lookup(address), do: GenServer.whereis(address)
  def dynamic do
    key = String.to_atom(System.get_env("KEY", "directory"))
    mod = Keyword.fetch!(Application.fetch_env!(:my_app, :options), key)
    IO.inspect(lookup({:via, mod, :dynamic}) == self())
  end
  def finite do
    key = if System.get_env("KEY") == "label", do: :label, else: :directory
    mod = Keyword.get(Application.fetch_env!(:my_app, :options), key, Missing.Unused)
    IO.inspect(lookup({:via, mod, :finite}) == self())
  end
  def added do
    key = if System.get_env("KEY") == "label", do: :label, else: :extra
    mod = Keyword.get(Application.fetch_env!(:my_app, :options), key, MyApp.Directory)
    IO.inspect(lookup({:via, mod, :added}) == self())
  end
  def main do
    dynamic()
    finite()
    added()
  end
end
EX
exn emit-rust merged-address --actor --out-dir computed-boot
jq -e '[.[] | select(.role=="config") |
  [.line,.column,.atom,.config_receiver]] | sort ==
  [[2,38,"Elixir.Missing.Replaced",false],
   [2,38,"Elixir.MyApp.Second",true],
   [2,63,"Elixir.MyApp.Directory",true],
   [4,36,"Elixir.MyApp.Second",true]]' computed-boot/source-aliases.json
build_independent_program computed-boot
for workers in 1 2 4; do
  while read -r key add first last; do
    env -i PATH=/unavailable KEY="$key" ADD="$add" EXN_WORKER_THREADS="$workers" \
      computed-boot/target/debug/exnative-application >actual 2>stderr
    test ! -s stderr
    printf '{:%s, :dynamic}\ntrue\n{:%s, :finite}\ntrue\n{:%s, :added}\ntrue\n' \
      "$first" "$first" "$last" | diff -u - actual
  done <<'CASES'
label no original original
directory no second original
directory yes second second
extra yes second second
CASES
done

# A bounded key cannot select the unrelated field. A runtime atom can.
sed -i 's/label: MyApp.Directory/label: MyApp.Directory, unrelated: Missing.Unselected/' "$config"
exn explain-reachability merged-address --actor --entry MyApp.finite/0 |
  jq -e '[.source_aliases[] | select(.role=="config" and .config_receiver) |
    [.line,.column,.atom]] | sort ==
    [[2,38,"Elixir.MyApp.Second"],[2,63,"Elixir.MyApp.Directory"]]'
reject_dynamic() {
  if exn check merged-address --actor --entry "MyApp.${1:-dynamic}/0" --diagnostics json >stdout 2>stderr; then
    echo 'accepted an unresolved directory at a computed key' >&2
    exit 1
  fi
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  diff -u expected actual
}
sed 's/MyApp.Handler/Missing.Unselected/g;s/:handler)/:options, key path [:unrelated])/' expected-config-error >expected
reject_dynamic
sed -i 's/, unrelated: Missing.Unselected//' "$config"
sed -i '2s/MyApp.Second/Missing.Directory/' "$boot"
sed 's/MyApp.Handler/Missing.Directory/g;s/:handler)/:options, key path [:directory])/' expected-config-error >expected
reject_dynamic
sed -i 's/Missing.Directory/String.to_atom(System.get_env("DIRECTORY", "Elixir.MyApp.Second"))/' "$boot"
sed 's/:directory)/:options, key path [:directory])/' expected-unbounded-directory >expected
reject_dynamic

# Replacing the entire list supersedes even an unbounded loader field.
# The first duplicate supplies the module. Later duplicates remain data.
cat >merged-address/lib/main.ex <<'EX'
defmodule MyApp.Directory do
  def whereis_name(key) do
    IO.inspect({:original, key})
    self()
  end
end
defmodule MyApp.Second do
  def whereis_name(key) do
    IO.inspect({:second, key})
    self()
  end
end
defmodule MyApp do
  def lookup(address), do: GenServer.whereis(address)
  def dynamic do
    key = String.to_atom(System.get_env("KEY", "directory"))
    mod = Keyword.fetch!(Application.fetch_env!(:my_app, :options), key)
    IO.inspect(lookup({:via, mod, :dynamic}) == self())
  end
  def finite do
    key = if System.get_env("KEY") == "label", do: :label, else: :directory
    mod = Keyword.get(Application.fetch_env!(:my_app, :options), key, Missing.Unused)
    IO.inspect(lookup({:via, mod, :finite}) == self())
  end
  def added do
    key = if System.get_env("KEY") == "label", do: :label, else: :extra
    mod = Keyword.get(Application.fetch_env!(:my_app, :options), key, MyApp.Directory)
    IO.inspect(lookup({:via, mod, :added}) == self())
  end
  def main do
    dynamic()
    finite()
    added()
  end
  def change do
    Application.put_env(:my_app, :options, directory: Missing.Stale, label: MyApp.Directory)
    Application.put_all_env(my_app: [options: [directory: MyApp.Directory, label: MyApp.Second, label: Missing.Shadowed]])
    dynamic()
    finite()
  end
  def optional do
    if System.get_env("CHANGE") == "yes" do
      Application.put_env(:my_app, :options, directory: MyApp.Directory, label: MyApp.Second, other: Missing.Other)
    else
      :ok
    end
    dynamic()
  end
end
EX
exn emit-rust merged-address --actor --entry MyApp.change/0 --out-dir computed-written
jq -e '[.[] | select(.config_receiver or .receiver_argument) |
  [.line,.column,.atom]] | sort ==
  [[37,59,"Elixir.MyApp.Directory"],[37,83,"Elixir.MyApp.Second"]]' computed-written/source-aliases.json
build_independent_program computed-written
for workers in 1 2 4; do
  for key in label directory; do
    env -i PATH=/unavailable KEY="$key" EXN_WORKER_THREADS="$workers" \
      computed-written/target/debug/exnative-application >actual 2>stderr
    test ! -s stderr
    name=second
    if [[ $key == directory ]]; then name=original; fi
    printf '{:%s, :dynamic}\ntrue\n{:%s, :finite}\ntrue\n' "$name" "$name" | diff -u - actual
  done
done

sed -i 's/String.to_atom(System.get_env("DIRECTORY", "Elixir.MyApp.Second"))/MyApp.Second/' "$boot"
sed 's/MyApp.Handler/Missing.Other/g;s/:handler)/:options, key path [:other])/' expected-config-error >expected
reject_dynamic optional
sed -i 's/label: MyApp.Second, label: Missing.Shadowed/label: Missing.After, label: MyApp.Second/' merged-address/lib/main.ex
sed 's/MyApp.Handler/Missing.After/g;s/:handler)/:options, key path [:label])/' expected-config-error >expected
reject_dynamic change
sed -i 's/label: Missing.After/label: String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second"))/' merged-address/lib/main.ex
sed 's|config/runtime.exs|An application write|;s/:directory)/:options, key path [:label])/' expected-unbounded-directory >expected
reject_dynamic change

# A finite selector can exclude a numeric sibling without changing the
# list layout. A recursive caller sees both the initial and swapped rows.
cat >"$config" <<'EX'
import Config
config :my_app, :options, directory: MyApp.Directory, label: MyApp.Second, retries: 3
EX
cat >"$boot" <<'EX'
import Config
config :my_app, :options, []
EX
cat >merged-address/lib/main.ex <<'EX'
defmodule MyApp.Directory do
  def whereis_name(key) do
    IO.inspect({:original, key})
    self()
  end
end
defmodule MyApp.Second do
  def whereis_name(key) do
    IO.inspect({:second, key})
    self()
  end
end
defmodule MyApp do
  def lookup(address), do: GenServer.whereis(address)
  def main, do: cycle(1)
  def cycle(n) do
    key = if System.get_env("KEY") == "label", do: :label, else: :directory
    module = Keyword.fetch!(Application.fetch_env!(:my_app, :options), key)
    IO.inspect(lookup({:via, module, :recursive}) == self())
    Application.put_env(:my_app, :options, directory: MyApp.Second, label: MyApp.Directory, retries: 1)
    if n > 0, do: cycle(n - 1), else: :ok
  end
end
EX
exn emit-rust merged-address --actor --out-dir computed-recursive
jq -e '[.[] | select(.config_receiver or .receiver_argument) |
  [.line,.column,.atom]] | sort ==
  [[2,38,"Elixir.MyApp.Directory"],[2,62,"Elixir.MyApp.Second"],
   [20,55,"Elixir.MyApp.Second"],[20,76,"Elixir.MyApp.Directory"]]' computed-recursive/source-aliases.json
check_swapped_directories() {
  local out=$1
  build_independent_program "$out"
  for workers in 1 2 4; do
    for key in label directory; do
      env -i PATH=/unavailable KEY="$key" EXN_WORKER_THREADS="$workers" \
        "$out"/target/debug/exnative-application >actual 2>stderr
      test ! -s stderr
      first=original
      last=second
      if [[ $key == label ]]; then first=second; last=original; fi
      printf '{:%s, :recursive}\ntrue\n{:%s, :recursive}\ntrue\n' "$first" "$last" | diff -u - actual
    done
  done
}
check_swapped_directories computed-recursive

# Synchronize with the writer before the next recursive call. A write
# reached through a spawned function must contribute both new names.
cp merged-address/lib/main.ex before-spawn.ex
sed -i 's/^    Application.put_env.*/    parent = self()\n    spawn(fn ->\n  &\n      send(parent, :done)\n    end)\n    receive do\n      :done -> :ok\n    end/' merged-address/lib/main.ex
exn emit-rust merged-address --actor --out-dir spawned-directory
jq -e '[.[] | select(.config_receiver or .receiver_argument) |
  [.line,.column,.atom]] | sort ==
  [[2,38,"Elixir.MyApp.Directory"],[2,62,"Elixir.MyApp.Second"],
   [22,57,"Elixir.MyApp.Second"],[22,78,"Elixir.MyApp.Directory"]]' spawned-directory/source-aliases.json
check_swapped_directories spawned-directory
mv before-spawn.ex merged-address/lib/main.ex

# Only an unconditional replacement can displace a numeric first value.
echo 'config :my_app, :options, directory: 42' >>"$boot"
sed 's/:directory)/:options, key path [:directory])/' expected-unbounded-directory >expected
reject_dynamic main
sed -i 's/directory: MyApp.Directory/directory: 42/' "$config"
sed -i '3cif System.get_env("SET"), do: config(:my_app, :options, directory: MyApp.Directory), else: :ok' "$boot"
echo 'error[EXN-GENSERVER]: expected a known set of via directories' >expected
reject_dynamic main
sed -i '3cconfig :my_app, :options, directory: MyApp.Directory' "$boot"
exn emit-rust merged-address --actor --out-dir replaced-numeric
jq -e '[.[] | select(.config_receiver or .receiver_argument) |
  [.line,.column,.atom]] | sort ==
  [[2,49,"Elixir.MyApp.Second"],[3,38,"Elixir.MyApp.Directory"],
   [20,55,"Elixir.MyApp.Second"],[20,76,"Elixir.MyApp.Directory"]]' replaced-numeric/source-aliases.json
check_swapped_directories replaced-numeric
sed -i '3d' "$boot"
sed -i 's/directory: 42/directory: MyApp.Directory/' "$config"
sed -i 's/directory: MyApp.Second, label: MyApp.Directory, retries: 1/directory: Missing.Late, label: MyApp.Directory, retries: 1/' merged-address/lib/main.ex
sed 's/MyApp.Handler/Missing.Late/g;s/:handler)/:options, key path [:directory])/' expected-config-error >expected
reject_dynamic main
sed -i 's/directory: Missing.Late/directory: MyApp.Second/' merged-address/lib/main.ex
sed -i 's/label: MyApp.Second/label: 42, label: MyApp.Second/' "$config"
echo 'error[EXN-GENSERVER]: expected a known set of via directories' >expected
reject_dynamic main

# A merge of a different field, including an empty merge, leaves the
# existing directory available on the first read before the update.
sed -i 's/label: 42, label: MyApp.Second/label: MyApp.Second/' "$config"
sed -i '/^    key = if /c\    key = :directory' merged-address/lib/main.ex
check_recursive_directory() {
  local out=$1
  exn emit-rust merged-address --actor --out-dir "$out"
  jq -e '[.[] | select(.config_receiver or .receiver_argument) |
  [.line,.column,.atom]] | sort ==
  [[2,38,"Elixir.MyApp.Directory"],[20,55,"Elixir.MyApp.Second"]]' "$out"/source-aliases.json
  build_independent_program "$out"
  for workers in 1 2 4; do
    env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
      "$out"/target/debug/exnative-application >actual 2>stderr
    test ! -s stderr
    printf '{:original, :recursive}\ntrue\n{:second, :recursive}\ntrue\n' | diff -u - actual
  done
}
check_recursive_directory inherited-directory
echo 'config :my_app, :options, label: MyApp.Directory' >>"$boot"
check_recursive_directory sibling-directory
exn explain-reachability merged-address --actor |
  jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument) |
    [.line,.column,.atom]] | sort ==
    [[2,38,"Elixir.MyApp.Directory"],[20,55,"Elixir.MyApp.Second"]]'
sed -i 's/directory: MyApp.Directory/directory: Missing.Inherited/' "$config"
sed 's/MyApp.Handler/Missing.Inherited/g;s/:handler)/:options, key path [:directory])/' expected-config-error >expected
reject_dynamic main

# With no loader the first pass sees a fixed value. The later write
# must still affect the second lookup, even with the same list layout.
sed -i 's/directory: Missing.Inherited/directory: MyApp.Directory/' "$config"
mv "$boot" runtime.saved
check_recursive_directory fixed-directory
sed -i 's/directory: MyApp.Second, label: MyApp.Directory/directory: Missing.Late, label: MyApp.Directory/' merged-address/lib/main.ex
sed 's/MyApp.Handler/Missing.Late/g;s/:handler)/:options, key path [:directory])/' expected-config-error >expected
reject_dynamic main
sed -i 's/directory: Missing.Late/directory: MyApp.Second/' merged-address/lib/main.ex
sed -i 's/directory: MyApp.Directory, label:/directory: 42, directory: MyApp.Directory, label:/' "$config"
echo 'error[EXN-GENSERVER]: expected a known set of via directories' >expected
reject_dynamic main

# A conditional has another possible receiver. A field from one
# branch cannot justify specializing the entire result.
sed -i 's/directory: 42, directory:/directory:/' "$config"
sed -i 's/module = \(Keyword.fetch!.*\)/module = if System.get_env("THIRD") == "yes", do: \1, else: Missing.Third/' merged-address/lib/main.ex
echo 'error[EXN-GENSERVER]: expected a known set of via directories' >expected
reject_dynamic main
mv runtime.saved "$boot"
echo 'error[EXN-GENSERVER]: expected a known set of via directories' >expected
reject_dynamic main
