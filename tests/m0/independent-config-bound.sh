# Aliases share a key until rebound. Preserve all possible winners and
# evaluate discarded expressions, including their effects.
(
mkdir config-bound
cp expected-config-error config-bound/
cd config-bound
prior=../config-updates/put
cases=(literal put updated merge chain values edited_put edited_merge edited_literal readsecond alias writes prior_key labels copied_key read_key)
bad=(literal_bad put_bad updated_bad merge_bad chain_bad values_bad rebound snapshot2 captured2)
for k in literal put updated merge chain values literal_bad put_bad updated_bad merge_bad chain_bad values_bad;do
 mkdir "$k";cp -r "$prior/"{config,lib,mix.exs} "$k/";t=$k/lib/main.ex;cfg=$k/config/config.exs;sed -i '3d' "$cfg"
 sed -i '11s/MyApp.First/Missing.Old/' "$t"
 case "$k" in
 literal*)map='%{k1 => m, k1 => MyApp.Second}';;
 put*)map='Map.put(%{k1 => m}, k1, MyApp.Second)';;
 updated*)map='Map.put(env, k1, MyApp.Second)';;
 merge*)map='Map.merge(%{k1 => m}, %{k1 => MyApp.Second})';;
 chain*)map='Map.put(Map.put(%{}, k1, m), k1, MyApp.Second)';;
 values*)map='%{k1 => m, k2 => MyApp.First, k1 => MyApp.Second}';;
 esac
 if [[ $k = *_bad ]];then map=${map//MyApp.Second/Missing.Live};fi
 sed -i "14,16c\\    Application.put_env(:my_app, :map, $map)" "$t"
 if [[ $k = updated* ]];then sed -i '14i\    env = %{k1 => m}' "$t";fi
 if [[ $k != values* ]];then sed -i '13d' "$t";fi
done
for k in edited_put edited_merge edited_literal readsecond alias writes rebound prior_key labels;do
 seed=literal
 case $k in edited_put) seed=put;;edited_merge) seed=merge;;readsecond|labels) seed=values;;esac
 mkdir "$k";cp -r "$seed/"{config,lib,mix.exs} "$k/";t=$k/lib/main.ex
 case $k in
 edited_*)
   # parser corpus: captured config-bound
   echo 'config :my_app, :map, %{pick: Missing.Startup}' >>"$k/config/config.exs"
   capture_parser_source config-bound "$k/config/config.exs"
   ;;
 readsecond)sed -i '15s/, k1)/, k2)/' "$t";;
 alias)sed -i '13i\    copied = k1
 13s/, k1 =>/, copied =>/' "$t";;
 writes)sed -i '13s/=> m/=> (IO.puts("old"); m)/' "$t";;
 rebound)sed -i '13c\    env = %{k1 => m}\n    k1 = String.to_atom(System.get_env("B","second"))\n    Application.put_env(:my_app, :map, Map.put(env, k1, MyApp.Second))
 14s/, k1)/, :pick)/' "$t";;
 prior_key)sed -i '13s/k1 => MyApp.Second/k1 => MyApp.Second, data: Missing.Noise/
 14s/, k1)/, :pick)/' "$t";;
 labels)sed -i '14s/MyApp.First/Missing.Data/' "$t";;
 esac
done
for k in snapshot2 captured2 copied_key read_key;do
 mkdir "$k";cp -r "$prior/"{config,lib,mix.exs} "$k/";t=$k/lib/main.ex
 case "$k" in
 snapshot2|captured2)
 sed -i '13d;15s/Map.put(env/Map.put(Application.fetch_env!(:my_app, :map)/;16d;17c\    _ = Map.fetch!(Application.fetch_env!(:my_app, :map), k1)\n    mod = Map.fetch!(env, :init)' "$t"
 if [[ $k  = captured2 ]];then sed -i 's/mod = Map.fetch!(env, :init)/mod = Map.fetch!(env, k1)/' "$t";fi;;
 copied_key|read_key)
 sed -i '13c\    k2 = k1
 16d' "$t";if [[ $k  = copied_key ]];then sed -i '15s/k1/k2/' "$t";else sed -i '16s/k1/k2/' "$t";fi;;
 esac
done
for mode in native actor;do
 for k in "${cases[@]}";do
   pkg="$k-$mode-out"
   exn emit-rust "$k" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
   case "$k" in
     literal|edited_literal|prior_key) roles='[["main.ex",13,57,"Elixir.MyApp.Second"]]' ;;
     put|edited_put) roles='[["main.ex",13,64,"Elixir.MyApp.Second"]]' ;;
     updated) roles='[["main.ex",14,57,"Elixir.MyApp.Second"]]' ;;
     merge|edited_merge) roles='[["main.ex",13,70,"Elixir.MyApp.Second"]]' ;;
     chain) roles='[["main.ex",13,73,"Elixir.MyApp.Second"]]' ;;
     values) roles='[["main.ex",14,76,"Elixir.MyApp.Second"]]' ;;
     readsecond) roles='[["main.ex",14,57,"Elixir.MyApp.First"],["main.ex",14,76,"Elixir.MyApp.Second"]]' ;;
     alias) roles='[["main.ex",14,61,"Elixir.MyApp.Second"]]' ;;
     writes) roles='[["main.ex",13,75,"Elixir.MyApp.Second"]]' ;;
     labels) roles='[["main.ex",14,77,"Elixir.MyApp.Second"]]' ;;
     copied_key|read_key) roles='[["main.ex",11,9,"Elixir.MyApp.First"]]' ;;
     *)exit 1;;
   esac
   jq -e --argjson roles "$roles" '
     [.[] | select(.config_receiver or .receiver_argument) |
      [(.file|split("/")[-1]),.line,.column,.atom]] | sort == $roles
   ' "$pkg/source-aliases.json"
   build_independent_program "$pkg"
   for b in pick other;do
     name=second
     if [[ $k = copied_key || $k = read_key || ($b = other && $k = readsecond) ]];then name=first;fi
     { if [[ $k = writes ]];then echo old;fi;echo "{:ok, {:$name, :atom}}"; } >expected
     for workers in 1 2 4;do
       env -i PATH=/unavailable A=pick B="$b" EXN_WORKER_THREADS="$workers" "$pkg/target/debug/exnative-application" >actual 2>stderr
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
     rebound) path=':map, key path [:pick]';name=Missing.Old ;;
     snapshot2|captured2) path=':map, key path [:init]';name=Missing.Old ;;
     *_bad) path=':map, key path [<computed>]' ;;
     *)exit 1;;
   esac
   sed "s/MyApp.Handler/$name/g;s/:handler)/$path)/" expected-config-error >expected
   tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
   diff -u expected actual
 done
done
)
