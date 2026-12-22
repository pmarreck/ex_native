# A runtime key may equal another variable. Reading the same bound key
# after an insertion always observes that insertion or a later one.
(
mkdir config-updates
cp expected-config-error config-updates/
cd config-updates
prior=../config-projected/live
cases=(put empty distinct sibling deep reused)
bad=(earlier saved different skipped empty_bad distinct_bad deep_bad)
for k in "${cases[@]}" "${bad[@]}";do
 mkdir "$k";cp -r "$prior/"{config,lib,mix.exs} "$k/"
 t=$k/lib/main.ex;cfg=$k/config/config.exs
 if [[ $k = *_bad || $k = sibling ]];then sed -i '11s/MyApp.First/Missing.Live/' "$t";fi
 case "$k" in
 sibling)sed -i '12s/=> m/=> m, other: MyApp.Second/;13s/String.to_atom(System.get_env("FIELD","pick"))/:other/' "$t";;
 deep*)sed -i '12s/=> m/=> %{a: %{run: m, data: Missing.Noise}}/;13s/mod = /mod = Map.fetch!(Map.fetch!(/;13s/$/, :a), :run)/' "$t";;
 distinct*)sed -i '12s/=> m/=> m, String.to_atom(System.get_env("B","other")) => MyApp.Second/' "$t";;

 *)
 echo 'config :my_app, :map, %{init: Missing.Old}' >>"$cfg"
 sed -i '12,13c\    k1 = String.to_atom(System.get_env("A","pick"))\n    k2 = String.to_atom(System.get_env("B","second"))\n    env = Application.fetch_env!(:my_app, :map)\n    Application.put_env(:my_app, :map, Map.put(env, k1, m))\n    Application.put_env(:my_app, :map, Map.put(Application.fetch_env!(:my_app, :map), k2, MyApp.Second))\n    mod = Map.fetch!(Application.fetch_env!(:my_app, :map), k1)' "$t"
    if [[ $k = empty* ]];then sed -i '3s/init: Missing.Old//' "$cfg";fi;;
 esac
 case "$k" in
 earlier)sed -i '14i\    IO.inspect(apply(Map.fetch!(Application.fetch_env!(:my_app, :map), k1), :run, [:before]))' "$t";;
 saved)sed -i '16s/Application.fetch_env!(:my_app, :map)/env/' "$t";;
 different)sed -i '17s/, k1)/, String.to_atom(System.get_env("C","init")))/' "$t";;
 skipped)sed -i '15s/    Application/    if System.get_env("NEXT"), do: Application/;15s/$/, else: :ok/' "$t";;
 reused)sed -i '15s/k1, m/k1, Missing.Dead/;16s/k2, MyApp.Second/k1, MyApp.Second/;13d;11d' "$t";;
 esac
done
for mode in native actor;do
 for k in "${cases[@]}";do
   pkg="$k-$mode-out"
   exn emit-rust "$k" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
   case "$k" in
     put|empty) roles='[["main.ex",11,9,"Elixir.MyApp.First"],["main.ex",16,91,"Elixir.MyApp.Second"]]' ;;
     distinct) roles='[["main.ex",11,9,"Elixir.MyApp.First"],["main.ex",12,140,"Elixir.MyApp.Second"]]' ;;
     sibling) roles='[["main.ex",12,100,"Elixir.MyApp.Second"]]' ;;
     deep) roles='[["main.ex",11,9,"Elixir.MyApp.First"]]' ;;
     reused) roles='[["main.ex",14,91,"Elixir.MyApp.Second"]]' ;;
     *)exit 1;;
   esac
   jq -e --argjson roles "$roles" '
     [.[] | select(.config_receiver or .receiver_argument) |
      [(.file|split("/")[-1]),.line,.column,.atom]] | sort == $roles
   ' "$pkg/source-aliases.json"
   build_independent_program "$pkg"
   for b in init other;do
     name=second
     if [[ $k = deep || ($b = other && $k != sibling && $k != reused) ]];then name=first;fi
     echo "{:ok, {:$name, :atom}}" >expected
     for workers in 1 2 4;do
       env -i PATH=/unavailable A=init B="$b" KEY=init FIELD=init EXN_WORKER_THREADS="$workers" "$pkg/target/debug/exnative-application" >actual 2>stderr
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
     deep_bad) path=':map, key path [<computed>, :a, :run]' ;;
     empty_bad|distinct_bad) path=':map, key path [<computed>]' ;;
     *) path=':map, key path [:init]';name=Missing.Old ;;
   esac
   sed "s/MyApp.Handler/$name/g;s/:handler)/$path)/" expected-config-error >expected
   tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
   diff -u expected actual
 done
done
)
