#!/usr/bin/env bash
# The directory is a module. The same atom as key and state remains data.
# Check the forwarded lookup before either startup API needs its callbacks.
set -euo pipefail
mkdir -p directories/{config,lib}
cp configured-handler/mix.exs directories/mix.exs
cat >directories/lib/main.ex <<'EX'
defmodule MyApp.Directory do
  def whereis_name(key), do: Process.whereis(key) || :undefined
  def register_name(key, pid) do
    Process.register(pid, key)
    :yes
  end
  def unregister_name(key), do: Process.unregister(key)
end

defmodule MyApp do
  use GenServer
  @impl true
  def init(key), do: {:ok, key}

  def lookup(address), do: GenServer.whereis(address)
  def start(address, label), do: :gen_server.start(address, MyApp, label, [])

  def main do
    directory = Application.fetch_env!(:my_app, :directory)
    label = Application.fetch_env!(:my_app, :label)
    IO.inspect(lookup({:via, directory, label}))
    {:ok, pid} = GenServer.start(MyApp, label, name: {:via, directory, IO.inspect(label)})
    IO.inspect(lookup({:via, directory, label}) == pid)
    IO.inspect(:sys.get_state(pid))
    IO.inspect(Process.whereis(label) == pid)
    GenServer.stop(pid)
    {:ok, next} = start({:via, directory, label}, label)
    IO.inspect(GenServer.whereis({:via, directory, label}) == next)
    GenServer.stop(next)
    IO.inspect(lookup({:via, directory, label}))
  end
end

defmodule MyApp.Second do
  def whereis_name(_key), do: Process.whereis(:alternative) || :undefined
  def register_name(_key, pid) do
    Process.register(pid, :alternative)
    :yes
  end
  def unregister_name(_key), do: Process.unregister(:alternative)
end
EX
config=directories/config/config.exs
boot=directories/config/runtime.exs
cat >"$config" <<'EX'
import Config
config :my_app, :directory, MyApp.Directory
config :my_app, :label, MyApp.Directory
EX
exn explain-reachability directories --actor | jq -e '
  .source_aliases | map(select(.role=="config")) |
  length==2 and all(.[]; .atom=="Elixir.MyApp.Directory") and
  (map(select(.config_receiver) | .config_path)==[["my_app","directory"]])'

reject_directory() {
  if exn check "${2:-directories}" --actor --diagnostics json >stdout 2>stderr; then
    echo "accepted $1 as a configured directory" >&2
    exit 1
  fi
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  diff -u expected actual
}
sed -i 's/:directory, MyApp.Directory/:directory, MyApp.Disabled/' "$config"
sed 's/MyApp.Handler/MyApp.Disabled/g;s/:handler/:directory/' expected-config-error >expected
reject_directory 'a missing static module'

# Both arms replace the unavailable default. Only the selected directory
# can resolve its registration. IO.inspect in the key must run exactly once.
cat >"$boot" <<'EX'
import Config
if System.get_env("CHOOSE") == "yes" do
  config :my_app, :directory, MyApp.Second
else
  config :my_app, :directory, MyApp.Directory
end
EX
exn explain-reachability directories --actor | jq -e '
  .source_aliases | map(select(.role=="config")) |
  length==4 and (map(select(.config_receiver)) |
    length==2 and all(.[]; .config_path==["my_app","directory"]) and
    (map(.atom) | sort)==["Elixir.MyApp.Directory","Elixir.MyApp.Second"])'
exn emit-rust directories --actor --out-dir directory-program
build_independent_program directory-program
for workers in 1 2 4; do
  for choice in yes no; do
    local_name=true
    if [[ $choice == yes ]]; then local_name=false; fi
    env -i PATH=/unavailable CHOOSE="$choice" EXN_WORKER_THREADS="$workers" \
      directory-program/target/debug/exnative-application >actual 2>stderr
    test ! -s stderr
    printf '%s\n' nil MyApp.Directory true MyApp.Directory "$local_name" true nil | diff -u - actual
  done
done

sed -i 's/MyApp.Second/MyApp.Missing/' "$boot"
sed 's/MyApp.Handler/MyApp.Missing/g;s/:handler/:directory/' expected-config-error >expected
reject_directory 'a missing choice at startup'
sed -i 's/MyApp.Missing/String.to_atom(System.get_env("DIR", "Elixir.MyApp.Directory"))/' "$boot"
cat >expected <<'TEXT'
error[EXN-CONFIG-MODULE]: config/runtime.exs computes a module for
(config :my_app, :directory) whose possible names are unknown at build time

  A module chosen at run time must come from a set compiled into the
  executable. ExNative cannot load additional modules after startup.

  Limit the choice to modules compiled into the executable and name
  them in build-time configuration.

  See docs/decisions/0011-closed-world-modules.md.
TEXT
cp expected expected-unbounded-directory
reject_directory 'an unbounded name at startup'

# With no initial setting, analysis must still identify the runtime read.
# No earlier lookup can diagnose the missing directory on this path.
sed -i '/^config :my_app, :directory,/d' "$config"
sed -i '/^  def lookup/,$d' directories/lib/main.ex
# parser corpus: captured directories-append
cat >>directories/lib/main.ex <<'EX'
  def main, do: :gen_server.start({:via, Application.fetch_env!(:my_app, :directory), :k}, MyApp, :x, [])
end
EX
capture_parser_source directories-append directories/lib/main.ex
reject_directory 'an unbounded Erlang registration with no initial setting'

# Mixed keyword entries share a list layout. Only the directory is called.
mkdir -p nested/{config,lib}
cp directories/mix.exs nested/
cat >nested/config/config.exs <<'EX'
import Config
config :my_app, :options, directory: MyApp.Directory, label: Missing.Data
EX
cat >nested/lib/main.ex <<'EX'
defmodule MyApp.Directory do
  def whereis_name(key) do
    IO.inspect(key)
    self()
  end
end
defmodule MyApp do
  def lookup(address), do: GenServer.whereis(address)
  def main do
    first = Application.fetch_env!(:my_app, :options)[:directory]
    second = Keyword.get(Application.fetch_env!(:my_app, :options), :directory)
    third = Keyword.fetch!(Application.fetch_env!(:my_app, :options), :directory)
    IO.inspect(GenServer.whereis({:via, Application.fetch_env!(:my_app, :options)[:directory], :inline}) == self())
    IO.inspect(lookup({:via, first, :access}) == self())
    IO.inspect(lookup({:via, second, :get}) == self())
    IO.inspect(lookup({:via, third, :fetch}) == self())
  end
end
EX
exn explain-reachability nested --actor | jq -e '
  .source_aliases | map(select(.role=="config")) |
  length==2 and (map(select(.config_receiver) | .config_path)==[["my_app","options","directory"]])'
exn emit-rust nested --actor --out-dir nested-program
build_independent_program nested-program
for workers in 1 2 4; do
  env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
    nested-program/target/debug/exnative-application >actual 2>stderr
  test ! -s stderr
  printf '%s\n' :inline true :access true :get true :fetch true | diff -u - actual
done
sed -i 's/MyApp.Directory/MyApp.Missing/' nested/config/config.exs
sed 's/MyApp.Handler/MyApp.Missing/g;s/:handler/:options, key path [:directory]/' expected-config-error >expected
reject_directory 'a missing keyword entry' nested
sed -i '/:inline/d' nested/lib/main.ex
reject_directory 'a missing keyword entry forwarded to a helper' nested

# Both runtime choices supersede the unavailable initial field.
# parser corpus: captured nested-append
cat >>nested/lib/main.ex <<'EX'

defmodule MyApp.Second do
  def whereis_name(key) do
    IO.inspect({:second, key})
    self()
  end
end
EX
capture_parser_source nested-append nested/lib/main.ex
cat >nested/config/runtime.exs <<'EX'
import Config
config :my_app, :options,
  directory: if(System.get_env("CHOOSE") == "yes", do: MyApp.Directory, else: MyApp.Second)
EX
exn explain-reachability nested --actor | jq -e '
  .source_aliases | map(select(.role=="config" and .config_receiver)) |
  length==2 and all(.[]; .config_path==["my_app","options","directory"]) and
  (map(.atom)|sort)==["Elixir.MyApp.Directory","Elixir.MyApp.Second"]'
exn emit-rust nested --actor --out-dir nested-boot
build_independent_program nested-boot
check_directory_choices() {
  local workers choice
  for workers in 1 2 4; do
    for choice in yes no; do
      env -i PATH=/unavailable CHOOSE="$choice" EXN_WORKER_THREADS="$workers" \
        "$1"/target/debug/exnative-application >actual 2>stderr
      test ! -s stderr
      if [[ $choice == yes ]]; then
        printf '%s\n' :access true :get true :fetch true | diff -u - actual
      else
        printf '%s\n' '{:second, :access}' true '{:second, :get}' true '{:second, :fetch}' true | diff -u - actual
      fi
    done
  done
}
check_directory_choices nested-boot

# Startup can add a field or create the whole list. An equal atom
# under another key remains data, even when both callbacks are used.
cp -r nested added
cat >added/config/config.exs <<'EX'
import Config
config :my_app, :options, label: MyApp.Directory
EX
cp -r nested created
cat >created/config/config.exs <<'EX'
import Config
EX
for project in added created; do
  exn explain-reachability "$project" --actor 2>startup-warnings | jq -e --arg project "$project" '
    [.source_aliases[] | select(.role=="config")] as $all |
    [$all[] | select(.config_receiver)] as $owners |
    ($owners | map(.atom) | sort) == ["Elixir.MyApp.Directory", "Elixir.MyApp.Second"] and
    all($owners[]; .config_path==["my_app","options","directory"]) and
    ([$all[] | select(.config_path==["my_app","options","label"] and (.config_receiver|not)) | .atom] ==
     (if $project=="added" then ["Elixir.MyApp.Directory"] else [] end))'
  if grep -F "function combine/3 is unused" startup-warnings; then exit 1; fi
  exn emit-rust "$project" --actor --out-dir "$project-program"
  jq -e '.original == {} and .original_macro_expansions == {} and
    .unmeasured_macro_functions == []' "$project-program/reachability.json"
  build_independent_program "$project-program"
  check_directory_choices "$project-program"
  sed -i 's/MyApp.Second/MyApp.Missing/' "$project/config/runtime.exs"
  reject_directory 'a missing newly configured directory' "$project"
done

# Exercise fetch! in isolation. A successful projection by another
# operator from this setting must not supply the evidence for it.
test ! -e directory-fetch-only
cp -r added directory-fetch-only
cp nested/config/runtime.exs directory-fetch-only/config/runtime.exs
# parser corpus: captured directory-fetch
sed '/^    first =/d; /^    second =/d; /IO.inspect(lookup.*:fetch/!{ /IO.inspect(lookup/d; }' nested/lib/main.ex >directory-fetch-only/lib/main.ex
capture_parser_source directory-fetch directory-fetch-only/lib/main.ex
exn explain-reachability directory-fetch-only --actor | jq -e '
  [.source_aliases[] | select(.role=="config")] as $all |
  ([$all[] | select(.config_receiver) | [.config_path[-1], .atom]] | sort) ==
    [["directory","Elixir.MyApp.Directory"],["directory","Elixir.MyApp.Second"]] and
  [$all[] | select(.config_receiver|not) | [.config_path[-1], .atom]] ==
    [["label","Elixir.MyApp.Directory"]]'

# The name alone does not make a user function a projection.
mkdir -p shadow-fetch/{config,lib}
cp nested/mix.exs shadow-fetch/
cat >shadow-fetch/config/config.exs <<'EX'
import Config
config :my_app, :options, directory: Missing.Data
EX
cat >shadow-fetch/lib/main.ex <<'EX'
defmodule Keyword do
  def fetch!(_, _), do: MyApp.Directory
end
defmodule MyApp.Directory do
  def whereis_name(_), do: self()
end
defmodule MyApp do
  def main do
    module = Keyword.fetch!(Application.fetch_env!(:my_app, :options), :directory)
    GenServer.whereis({:via, module, :key})
  end
end
EX
exn explain-reachability shadow-fetch --actor | jq -e '
  [.source_aliases[] | select(.role=="config") | [.atom,.config_receiver]] ==
  [["Elixir.Missing.Data",false]]'

# A parent replacement invalidates an earlier proof. Conversely, a
# mandatory assignment after a scalar must establish the field again.
cat >directory-fetch-only/config/runtime.exs <<'EX'
import Config
config :my_app, :options, 5
config :my_app, :options, directory: MyApp.Second
EX
exn explain-reachability directory-fetch-only --actor | jq -e '
  [.source_aliases[] | select(.role=="config" and .config_receiver) | .atom] ==
  ["Elixir.MyApp.Second"]'
cat >directory-fetch-only/config/runtime.exs <<'EX'
import Config
config :my_app, :options, directory: MyApp.Second
config :my_app, :options, 5
EX

# An optional write alone cannot prove that a lookup succeeds.
cat >added/config/runtime.exs <<'EX'
import Config
if System.get_env("CHOOSE") == "yes", do: config(:my_app, :options, directory: MyApp.Directory), else: :ok
EX
for sample in added directory-fetch-only; do
  if exn check "$sample" --actor --diagnostics json >stdout 2>stderr; then
    echo "accepted an unproven directory in $sample" >&2
    exit 1
  fi
  tail -n1 stderr | jq -e '.code=="EXN-GENSERVER" and .message=="expected a known set of via directories"'
done

# Neither update may silently reuse the startup directory. The new
# module is absent. Each write must independently prevent dispatch.
cp -r nested changed
for write in 'Application.put_env(:my_app, :options, directory: MyApp.Other, label: Missing.Data)' \
  'Application.put_all_env(my_app: [options: [directory: MyApp.Other, label: Missing.Data]])'; do
  # parser corpus: captured directory-writes
  sed '/^    first =/i\    '"$write" nested/lib/main.ex >changed/lib/main.ex
  capture_parser_source directory-writes changed/lib/main.ex
  sed 's/MyApp.Handler/MyApp.Other/g;s/:handler)/:options, key path [:directory])/' expected-config-error >expected
  reject_directory "the changed directory after $write" changed
done

sed 's/MyApp.Handler/MyApp.Missing/g;s/:handler)/:options, key path [:directory])/' expected-config-error >expected
sed -i 's/MyApp.Second/MyApp.Missing/' nested/config/runtime.exs
reject_directory 'a missing nested startup choice' nested
sed -i 's/MyApp.Missing/String.to_atom(System.get_env("DIR", "Elixir.MyApp.Directory"))/' nested/config/runtime.exs
sed 's/:directory)/:options, key path [:directory])/' expected-unbounded-directory >expected
reject_directory 'an unbounded nested startup choice' nested
for project in added created; do
  cp nested/config/runtime.exs "$project/config/runtime.exs"
  reject_directory "an unbounded new directory in $project" "$project"
done

# A later write keeps the same list layout. The directory here is read as
# ordinary data. Narrowing it to the startup name would drop a case arm.
cat >nested/config/runtime.exs <<'EX'
import Config
config :my_app, :options, directory: MyApp.Directory
config :my_app, :more, directory: MyApp.Directory
EX
# parser corpus: captured directory-config
echo 'config :my_app, :more, directory: MyApp.Missing, label: Missing.Data' >>nested/config/config.exs
capture_parser_source directory-config nested/config/config.exs
cat >nested/lib/main.ex <<'EX'
defmodule MyApp do
  def main do
    Application.put_env(:my_app, :options, directory: :after_put, label: Missing.Data)
    first = Application.fetch_env!(:my_app, :options)[:directory]
    case first do
      :after_put -> IO.puts("put")
      _ -> IO.puts("stale")
    end
    Application.put_all_env(my_app: [more: [directory: :after_batch, label: Missing.Data]])
    second = Keyword.get(Application.fetch_env!(:my_app, :more), :directory)
    case second do
      :after_batch -> IO.puts("batch")
      _ -> IO.puts("stale")
    end
  end
end
EX
exn explain-reachability nested --actor | jq -e '
  [.source_aliases[] | select(.role=="config" and .config_receiver)] == []'
exn emit-rust nested --actor --out-dir mutable-keywords
build_independent_program mutable-keywords
for workers in 1 2 4; do
  env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
    mutable-keywords/target/debug/exnative-application >actual 2>stderr
  test ! -s stderr
  printf '%s\n' put batch | diff -u - actual
done

# An address saved before a change uses its original directory. The
# current lookup must use the first directory in the new list, even
# when the same field appears twice or an adjacent label is missing.
mkdir -p updates/{config,lib}
cp directories/mix.exs updates/
cat >updates/config/config.exs <<'EX'
import Config
config :my_app, :options, directory: MyApp.Directory, label: MyApp.Second
EX
cat >updates/lib/main.ex <<'EX'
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
  def query do
    key = :directory
    dir = Keyword.fetch!(Application.fetch_env!(:my_app, :options), key)
    IO.inspect(lookup({:via, dir, :fetch}) == self())
    get = Keyword.get(Application.fetch_env!(:my_app, :options), :directory)
    IO.inspect(GenServer.whereis({:via, get, :get}) == self())
    IO.inspect(GenServer.whereis({:via, Application.fetch_env!(:my_app, :options)[:directory], :access}) == self())
  end
  def replace do
    Application.put_env(:my_app, :options, directory: MyApp.Second, label: Missing.Data, directory: Missing.Shadowed)
    query()
  end
  def main do
    saved = Application.fetch_env!(:my_app, :options)[:directory]
    replace()
    IO.inspect(lookup({:via, saved, :saved}) == self())
    Application.put_all_env(my_app: [options: [directory: MyApp.Directory, label: MyApp.Second]])
    query()
  end
  def unknown do
    Application.put_env(:my_app, :options, directory: String.to_atom(System.get_env("DIRECTORY", "Elixir.MyApp.Second")))
    query()
  end
  def maybe do
    if System.get_env("CHANGE") == "yes" do
      Application.put_env(:my_app, :options, directory: MyApp.Second)
    else
      :ok
    end
    query()
  end
  def earlier do
    dir = Application.fetch_env!(:my_app, :options)[:directory]
    Application.put_env(:my_app, :options, directory: Missing.After)
    IO.inspect(GenServer.whereis({:via, dir, :saved}) == self())
  end
  def overwritten do
    Application.put_env(:my_app, :options, directory: String.to_atom(System.get_env("DIRECTORY", "Elixir.Missing.Stale")))
    replace()
  end
  def mixed do
    Application.put_env(:my_app, :options, directory: String.to_atom(System.get_env("DIRECTORY", "Elixir.Missing.Stale")))
    dir = if System.get_env("CHANGE") == "yes", do: Application.fetch_env!(:my_app, :options)[:directory], else: MyApp.Second
    GenServer.whereis({:via, dir, :choice})
  end
  def omitted do
    Application.put_env(:my_app, :options, label: MyApp.Second)
    dir = Application.fetch_env!(:my_app, :options)[:directory]
    GenServer.whereis({:via, dir, :omitted})
  end
  def computed do
    key = String.to_atom(System.get_env("KEY", "directory"))
    dir = Keyword.fetch!(Application.fetch_env!(:my_app, :options), key)
    IO.inspect(lookup({:via, dir, :computed}) == self())
  end
end
EX
exn emit-rust updates --actor --out-dir changed-address
build_independent_program changed-address
cat >expected <<'OUT'
{:second, :fetch}
true
{:second, :get}
true
{:second, :access}
true
{:original, :saved}
true
{:original, :fetch}
true
{:original, :get}
true
{:original, :access}
true
OUT
for workers in 1 2 4; do
  env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
    changed-address/target/debug/exnative-application >actual 2>stderr
  test ! -s stderr
  diff -u expected actual
done
jq -e '[.[] | select(.config_receiver or .receiver_argument) |
  [.line,.column,.atom,.config_receiver,.receiver_argument]] | sort ==
  [[2,38,"Elixir.MyApp.Directory",true,false],
   [24,55,"Elixir.MyApp.Second",false,true],
   [31,59,"Elixir.MyApp.Directory",false,true],
   [57,114,"Elixir.MyApp.Second",false,true]]' changed-address/source-aliases.json

# The explicit alternative in mixed/0 is a receiver in the source,
# regardless of which entry is run. Check it alongside reached writes.
check_update() {
  exn explain-reachability updates --actor --entry "MyApp.$1/0" |
    jq -e --argjson expected "$2" '
      [.source_aliases[] | select(.config_receiver or .receiver_argument) |
        [.line,.column,.atom]] | sort == ($expected + [[57,114,"Elixir.MyApp.Second"]])'
}
reject_update() {
  if exn check updates --actor --entry "MyApp.$1/0" --diagnostics json >stdout 2>stderr; then
    echo "accepted an invalid configured directory in $1" >&2
    exit 1
  fi
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  diff -u expected actual
}
check_update earlier '[[2,38,"Elixir.MyApp.Directory"]]'
check_update overwritten '[[24,55,"Elixir.MyApp.Second"]]'
check_update maybe '[[2,38,"Elixir.MyApp.Directory"],[40,57,"Elixir.MyApp.Second"]]'
sed 's|config/runtime.exs|An application write|;s/:directory)/:options, key path [:directory])/' expected-unbounded-directory >expected
reject_update unknown
reject_update mixed
echo 'error[EXN-GENSERVER]: expected a known set of via directories' >expected
reject_update omitted

# Keyword.fetch! only returns values for existing keys. Both names can
# supply the module, even though the second is data under a fixed key.
check_update computed '[[2,38,"Elixir.MyApp.Directory"],[2,62,"Elixir.MyApp.Second"]]'
exn emit-rust updates --actor --entry MyApp.computed/0 --out-dir computed-address
build_independent_program computed-address
for workers in 1 2 4; do
  for key in label directory; do
    env -i PATH=/unavailable KEY="$key" EXN_WORKER_THREADS="$workers" \
      computed-address/target/debug/exnative-application >actual 2>stderr
    test ! -s stderr
    name=original
    if [[ $key == label ]]; then name=second; fi
    printf '{:%s, :computed}\ntrue\n' "$name" | diff -u - actual
  done
done
sed -i 's/label: MyApp.Second/label: Missing.Label/' updates/config/config.exs
sed 's/MyApp.Handler/Missing.Label/g;s/:handler)/:options, key path [:label])/' expected-config-error >expected
reject_update computed
check_update earlier '[[2,38,"Elixir.MyApp.Directory"]]'

# A numeric sibling widens the list but cannot supply a directory.
# A numeric directory shadows the later atom and must fail closed.
sed -i 's/label: Missing.Label/retries: 3/' updates/config/config.exs
sed -i 's/label: Missing.Data, directory: Missing.Shadowed/retries: 1, directory: Missing.Shadowed/' updates/lib/main.ex
check_update replace '[[24,55,"Elixir.MyApp.Second"]]'
sed -i 's/directory: MyApp.Second, retries: 1/directory: 42, retries: 1/' updates/lib/main.ex
echo 'error[EXN-GENSERVER]: expected a known set of via directories' >expected
reject_update replace
sed -i 's/directory: 42, retries: 1/directory: MyApp.Second, label: Missing.Data/' updates/lib/main.ex
sed -i 's/retries: 3/label: Missing.Label/' updates/config/config.exs

# A definite overwrite removes the missing startup receiver. A saved
# read or a conditional assignment still needs it.
sed -i 's/directory: MyApp.Directory/directory: Missing.Startup/' updates/config/config.exs
check_update replace '[[24,55,"Elixir.MyApp.Second"]]'
sed 's/MyApp.Handler/Missing.Startup/g;s/:handler)/:options, key path [:directory])/' expected-config-error >expected
reject_update maybe
reject_update main

# The same overwrite rules apply after a separate runtime loader.
cat >updates/config/runtime.exs <<'EX'
import Config
config :my_app, :options, directory: Missing.Boot
EX
check_update replace '[[24,55,"Elixir.MyApp.Second"]]'
sed 's/MyApp.Handler/Missing.Boot/g;s/:handler)/:options, key path [:directory])/' expected-config-error >expected
reject_update maybe
