# Reading a key after a write can rule out the value of a default.
# Its effects still run. A later full replacement can remove that key.
(
mkdir config-present
cp expected-config-error config-present/
cd config-present
prior=../config-bound
cases=(get default access erlang called label label_default dynamic outer outer_default sideeffect fetch guarded absent_ok capture lost closure helper two_gets)
bad=(sideeffect_bad missing alias_bad choice before conditional saved_default after_reset stale replaced_bad)
for k in get default access erlang called label label_default dynamic outer outer_default sideeffect sideeffect_bad absent_ok missing alias_bad;do
 seed=copied_key
 case "$k" in label*|outer*|dynamic)seed=labels;;esac
 mkdir "$k";cp -r "$prior/$seed/"{config,lib,mix.exs} "$k/"
 t=$k/lib/main.ex
 sed -i 's/mod = Map.fetch!/mod = Map.get/' "$t"
 case "$k" in
 default|label_default|outer_default)sed -i '/mod = Map.get/s/, k1)/, k1, Missing.Fallback)/' "$t";;
 erlang)sed -i 's/mod = Map.get(\(.*\), k1)/mod = :maps.get(k1, \1, Missing.Fallback)/' "$t";;
 access)sed -i 's/mod = Map.get(\(.*\), k1)/mod = \1[k1]/' "$t";;
 called)sed -i 's/mod = Map.get(\(.*\), k1)/mod = Map.get(\1, k1, MyApp.Second)/' "$t";;
 sideeffect*)sed -i '/mod = Map.get/s/, k1)/, k1, (IO.puts("default"); Missing.Fallback))/' "$t";;
 absent_ok)sed -i '/mod = Map.get/s/, k1)/, :other, MyApp.Second)/;s/init: Missing.Old/init: MyApp.First/' "$t" "$k/config/config.exs";;
 missing)sed -i '/mod = Map.get/s/, k1)/, :init, Missing.Fallback)/' "$t";;
 alias_bad)sed -i '/mod = Map.get/s/, k1)/, k1, Missing.Fallback)/;11s/MyApp.First/Missing.Live/' "$t";;
 dynamic)sed -i 's/Missing.Data/String.to_atom(System.get_env("MODULE", "Elixir.MyApp.First"))/' "$t";;
 esac
 if [[ $k = sideeffect_bad ]];then sed -i '11s/MyApp.First/Missing.Live/' "$t";fi
 if [[ $k = outer* ]];then sed -i '/mod = Map.get/s/^    mod = \(.*\)/    IO.inspect(apply(\1, :run, [:atom]))/;/apply(mod/d' "$t";fi
done
for k in fetch guarded choice before conditional capture lost saved_default;do
 seed=default
 case "$k" in fetch|guarded|choice)seed=label_default;;esac
 mkdir "$k";cp -r "$seed/"{config,lib,mix.exs} "$k/";t=$k/lib/main.ex
 case "$k" in
 fetch|guarded)sed -i '15c\    mod = case Map.fetch(Application.fetch_env!(:my_app, :map), k1) do\n      {:ok, v} -> v\n      _ -> Missing.Fallback\n    end' "$t"
 if [[ $k = guarded ]];then sed -i 's/{:ok, v} ->/{:ok, v} when is_atom(v) ->/;s/k1 => MyApp.Second/k1 => 2/;s/Missing.Fallback/MyApp.First/' "$t";fi;;
 choice)sed -i '15s/, k1, Missing.Fallback)/, k2, Missing.Fallback)/' "$t";;
 before)sed -i '15i\    IO.inspect(apply(Map.get(env, k2, MyApp.Second), :run, [:atom]))' "$t";;
 conditional)sed -i '15s/    Application/    if System.get_env("GO"), do: Application/;15s/$/, else: :ok/' "$t";;
 capture)sed -i '16i\    saved = Application.fetch_env!(:my_app, :map)
 16s/Application.fetch_env!(:my_app, :map)/saved/' "$t";;
 lost)sed -i '16i\    Application.put_env(:my_app, :map, %{init: MyApp.First})
 16s/, Missing.Fallback)/, MyApp.Second)/' "$t";;
 saved_default)sed -i '16s/Application.fetch_env!(:my_app, :map)/env/' "$t";;
 esac
done
for k in closure helper after_reset stale two_gets replaced_bad;do
 seed=default
 case "$k" in replaced_bad)seed=lost;;esac
 mkdir "$k";cp -r "$seed/"{config,lib,mix.exs} "$k/";t=$k/lib/main.ex
 case "$k" in
 closure|helper)sed -i '16c\    f = fn -> Map.get(Application.fetch_env!(:my_app, :map), k1, MyApp.Second) end\n    key = String.to_atom(System.get_env("B","other"))\n    Application.put_env(:my_app, :map, %{key => MyApp.First})\n    mod = f.()' "$t"
 if [[ $k = helper ]];then sed -i '10i\  def read(k1), do: Map.get(Application.fetch_env!(:my_app, :map), k1, MyApp.Second)
 16d;19s/f.()/read(k1)/' "$t";fi
 sed -i 's/Missing.Old/MyApp.First/' "$k/config/config.exs";;
 after_reset|stale)sed -i '16c\    _ = Map.get(Application.fetch_env!(:my_app, :map), k1, MyApp.Second)\n    mod = Map.get(env, k1, MyApp.Second)' "$t";;
 replaced_bad)sed -i '16s/MyApp.First/Missing.Live/' "$t";;
 two_gets)sed -i '16i\    IO.inspect(apply(Map.get(Application.fetch_env!(:my_app, :map), k2, MyApp.Second), :run, [:also]))' "$t";;
 esac
 if [[ $k = stale ]];then sed -i '15s/Map.put(env/Map.put(Application.fetch_env!(:my_app, :map)/' "$t";fi
done
for mode in native actor;do
 for k in "${cases[@]}";do
   pkg="$k-$mode-out"
   exn emit-rust "$k" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
   case "$k" in
     get|default|access|erlang|called|sideeffect|capture|two_gets) roles='[["main.ex",11,9,"Elixir.MyApp.First"]]' ;;
     label*|outer*|fetch) roles='[["main.ex",14,77,"Elixir.MyApp.Second"]]' ;;
     dynamic) roles='[["main.ex",14,127,"Elixir.MyApp.Second"]]' ;;
     absent_ok) roles='[["main.ex",11,9,"Elixir.MyApp.First"],["main.ex",16,66,"Elixir.MyApp.Second"]]' ;;
     guarded) roles='[["main.ex",17,12,"Elixir.MyApp.First"]]' ;;
     lost) roles='[["main.ex",16,48,"Elixir.MyApp.First"],["main.ex",17,62,"Elixir.MyApp.Second"]]' ;;
     closure) roles='[["config.exs",3,31,"Elixir.MyApp.First"],["main.ex",11,9,"Elixir.MyApp.First"],["main.ex",16,66,"Elixir.MyApp.Second"],["main.ex",18,49,"Elixir.MyApp.First"]]' ;;
     helper) roles='[["config.exs",3,31,"Elixir.MyApp.First"],["main.ex",10,72,"Elixir.MyApp.Second"],["main.ex",12,9,"Elixir.MyApp.First"],["main.ex",18,49,"Elixir.MyApp.First"]]' ;;
     *)exit 1;;
   esac
   jq -e --argjson roles "$roles" '
     [.[] | select(.config_receiver or .receiver_argument) |
      [(.file|split("/")[-1]),.line,.column,.atom]] | sort == $roles
   ' "$pkg/source-aliases.json"
   build_independent_program "$pkg"
   for b in pick other;do
     name=first
     a=pick
     case "$k" in
       label*|outer*|dynamic|fetch)name=second;;
       absent_ok)if [[ $b = other ]];then a=other;else name=second;fi;;
       lost)if [[ $b = other ]];then a=init;else name=second;fi;;
       closure|helper)if [[ $b = other ]];then name=second;fi;;
     esac
     {
       if [[ $k = sideeffect ]];then echo default;fi
       if [[ $k = two_gets ]];then echo '{:ok, {:first, :also}}';fi
       echo "{:ok, {:$name, :atom}}"
     } >expected
     for workers in 1 2 4;do
       env -i PATH=/unavailable A="$a" B="$b" EXN_WORKER_THREADS="$workers" "$pkg/target/debug/exnative-application" >actual 2>stderr
       test ! -s stderr
       diff -u expected actual
     done
   done
 done
 for k in "${bad[@]}";do
   if exn check "$k" "--$mode" --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr;then
     echo "accepted an invalid configured callback in $k for $mode" >&2
     exit 1
   fi
   name=Missing.Live
   case "$k" in
     sideeffect_bad|alias_bad) path=':map, key path [<computed>]' ;;
     choice) path=':map, key path [<computed>]';name=Missing.Data ;;
     replaced_bad) path=':map, key path [:init]' ;;
     missing|before|conditional|saved_default|after_reset|stale) path=':map, key path [:init]';name=Missing.Old ;;
     *)exit 1;;
   esac
   sed "s/MyApp.Handler/$name/g;s/:handler)/$path)/" expected-config-error >expected
   tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
   diff -u expected actual
 done
done
)
