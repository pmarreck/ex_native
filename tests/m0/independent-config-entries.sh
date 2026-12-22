# Select the setting before interpreting a value as a callback.
# get_all_env snapshots the value at the time of the read.
(
mkdir config-entries
cp expected-config-error config-entries/
cd config-entries
base=../config-numeric/numeric_before
cases=(selected filtered indirect written saved shadowed helper_written)
bad=(missing rejected unbound select_bad written_bad saved_bad)
for k in "${cases[@]}" "${bad[@]}";do
 mkdir "$k";cp -r "$base/"{config,lib,mix.exs} "$k/"
 t=$k/lib/main.ex
 # parser corpus: captured config-entries
 echo 'config :my_app, :handler, MyApp.Second' >> "$k/config/config.exs"
 # parser corpus: captured config-entries
 echo 'config :my_app, :label, Missing.Label' >> "$k/config/config.exs"
 capture_parser_source config-entries "$k/config/config.exs"
 sed -i '11,20c\    IO.inspect(for {:handler, v} <- Application.get_all_env(:my_app), do: apply(v, :run, [:atom]))' "$t"
 case "$k" in
   filtered|rejected)sed -i '11s/{:handler, v} <- Application.get_all_env(:my_app),/{key, v} <- Application.get_all_env(:my_app), key == :handler,/' "$t";;
   indirect|select_bad|helper_written)sed -i '11c\    select(Application.get_all_env(:my_app), :handler)\n  end\n  defp select(entries, selected) do\n    IO.inspect(for {key, v} <- entries, key == selected, do: apply(v, :run, [:atom]))' "$t";;
   unbound)sed -i '11s/{:handler, v}/{_key, v}/' "$t";;
   saved*)sed -i '11c\    entries = Application.get_all_env(:my_app)\n    Application.put_env(:my_app, :handler, Missing.Late)\n    IO.inspect(for {:handler, v} <- entries, do: apply(v, :run, [:atom]))' "$t";;
   written*|shadowed)sed -i '11i\    Application.put_env(:my_app, :handler, MyApp.First)' "$t";;
 esac
 case "$k" in
   missing|rejected|select_bad|saved_bad|shadowed)sed -i 's/:handler, MyApp.Second/:handler, Missing.Real/' "$k/config/config.exs";;
   helper_written)sed -i '11i\    Application.put_env(:my_app, :handler, MyApp.First)' "$t";;
   written_bad)sed -i '11s/MyApp.First/Missing.Real/' "$t";;
 esac
done
for mode in native actor;do
 for k in "${cases[@]}";do
   pkg="$k-$mode-out"
   exn emit-rust "$k" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
   case "$k" in
     written|shadowed|helper_written)
       roles='[["main.ex",11,44,"Elixir.MyApp.First",false,true]]'
       echo '[ok: {:first, :atom}]' >expected;;
     selected|filtered|indirect|saved)
       roles='[["config.exs",3,27,"Elixir.MyApp.Second",true,false]]'
       echo '[ok: {:second, :atom}]' >expected;;
     *)exit 1;;
   esac
   jq -e --argjson roles "$roles" '
     [.[] | select(.config_receiver or .receiver_argument) |
      [(.file|split("/")[-1]),.line,.column,.atom,.config_receiver,.receiver_argument]] == $roles
   ' "$pkg/source-aliases.json"
   build_independent_program "$pkg"
   for workers in 1 2 4;do
     env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" "$pkg/target/debug/exnative-application" >actual 2>stderr
     test ! -s stderr
     diff -u expected actual
   done
 done
 for k in "${bad[@]}";do
   if exn check "$k" "--$mode" --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr;then
     echo "accepted a missing setting callback in $k for $mode" >&2
     exit 1
   fi
   case "$k" in
     unbound)sed 's/MyApp.Handler/Missing.Label/g;s/:handler)/:label)/' expected-config-error ;;
     *)sed 's/MyApp.Handler/Missing.Real/g' expected-config-error ;;
   esac >expected
   tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
   diff -u expected actual
 done
done
)
