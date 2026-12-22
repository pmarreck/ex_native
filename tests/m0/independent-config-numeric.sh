# A non-atom update can make an atom guard select the fallback. An
# earlier assertion that the setting is absent cannot supply a callback.
(
mkdir config-numeric
cp expected-config-error config-numeric/
cd config-numeric
cases=(empty empty_missing numeric numeric_raw read_before numeric_before binary tuple float)
bad=(branch prior_bad live_bad numeric_bad binary_bad tuple_bad)
for k in "${cases[@]}" "${bad[@]}";do
 seed=lost;case "$k" in numeric*|binary*|tuple*|float)seed=guarded;;read_before)seed=fetch;;branch)seed=conditional;;prior_bad)seed=before;;live_bad)seed=alias_bad;;esac
 mkdir "$k";cp -r "../config-present/$seed/"{config,lib,mix.exs} "$k/";t=$k/lib/main.ex
 case "$k" in
 empty*)sed -i '16s/%{init: MyApp.First}/%{}/' "$t";if [[ $k = empty_missing ]];then sed -i '17s/MyApp.Second/Missing.Fallback/
 18c\    try do\n      IO.inspect(apply(mod, :run, [:atom]))\n    rescue\n      e in UndefinedFunctionError -> IO.inspect({e.module, e.function, e.arity})\n    end' "$t";fi;;
 numeric*|binary*|tuple*|float)sed -i '14s/%{k1 => m, k2 => Missing.Data, k1 => 2}/Map.put(%{k1 => m, k2 => Missing.Data}, k1, 2)/' "$t"
 if [[ $k = numeric_raw ]];then sed -i '15s/Map.fetch(\(.*\), k1)/:maps.find(k1, \1)/' "$t";fi
 case "$k" in
   numeric_bad|binary_bad|tuple_bad)sed -i '15s/, k1)/, k2)/' "$t";;
 esac
 case "$k" in
   binary*)sed -i 's/, k1, 2)/, k1, "x")/' "$t";;
   tuple*)sed -i 's/, k1, 2)/, k1, {:x, :y})/' "$t";;
   float)sed -i 's/, k1, 2)/, k1, 2.5)/' "$t";;
 esac
 case "$k" in
   numeric_before|binary*|tuple*|float)sed -i '11i\    nil = Application.get_env(:my_app, :map)' "$t";;
 esac;;
 read_before)sed -i '11i\    nil = Application.get_env(:my_app, :map)' "$t";;
 branch)sed -i '15c\    case System.get_env("GO") do\n      "yes" -> Application.put_env(:my_app, :map, Map.put(env, k2, m))\n      _ -> :ok\n    end' "$t";;
 esac
done
for mode in native actor;do
 for k in "${cases[@]}";do
   pkg="$k-$mode-out"
   exn emit-rust "$k" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
   case "$k" in
     numeric|numeric_raw)roles='[["main.ex",17,12,"Elixir.MyApp.First"]]' ;;
     numeric_before|binary|tuple|float)roles='[["main.ex",18,12,"Elixir.MyApp.First"]]' ;;
     read_before)roles='[["main.ex",15,77,"Elixir.MyApp.Second"]]' ;;
     empty)roles='[["main.ex",17,62,"Elixir.MyApp.Second"]]' ;;
     empty_missing)roles='[["main.ex",17,62,"Elixir.Missing.Fallback"]]' ;;
     *)exit 1;;
   esac
   jq -e --argjson roles "$roles" '
     [.[] | select(.config_receiver or .receiver_argument) |
      [(.file|split("/")[-1]),.line,.column,.atom]] | sort == $roles
   ' "$pkg/source-aliases.json"
   build_independent_program "$pkg"
   for b in init other;do
     case "$k" in
       empty|read_before)echo '{:ok, {:second, :atom}}' ;;
       empty_missing)echo '{Missing.Fallback, :run, 1}' ;;
       numeric*|binary|tuple|float)echo '{:ok, {:first, :atom}}' ;;
       *)exit 1 ;;
     esac >expected
     for workers in 1 2 4;do
       env -i PATH=/unavailable A=init B="$b" EXN_WORKER_THREADS="$workers" "$pkg/target/debug/exnative-application" >actual 2>stderr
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
     live_bad) path=':map, key path [<computed>]' ;;
     numeric_bad|binary_bad|tuple_bad) path=':map, key path [<computed>]';name=Missing.Data ;;
     branch|prior_bad) path=':map, key path [:init]';name=Missing.Old ;;
     *)exit 1;;
   esac
   sed "s/MyApp.Handler/$name/g;s/:handler)/$path)/" expected-config-error >expected
   tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
   diff -u expected actual
 done
done
)
