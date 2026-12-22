# Independent runtime keys can name the same field even if that name
# never occurred in a literal or a startup setting.
(
mkdir config-projected
cp expected-config-error expected-unbounded-directory config-projected/
cd config-projected
prior=../config-incoming/copy
cases=(live copy list branch late prior nested)
bad=(bad unbounded copy_bad list_bad prior_bad nested_bad literal_bad static_bad)
for k in "${cases[@]}" "${bad[@]}";do
 mkdir "$k";cp -r "$prior/"{config,lib,mix.exs} "$k/"
 cfg=$k/config/config.exs;t=$k/lib/main.ex
 sed -i '2d' "$cfg"
 sed -i '12s/MyApp.key()/String.to_atom(System.get_env("KEY","pick"))/;13s/:pick/String.to_atom(System.get_env("FIELD","pick"))/' "$t"
 if [[ $k = copy* ]];then
   if [[ $k = copy_bad ]];then sed -i '2s/MyApp.First/Missing.Live/' "$cfg";fi
 else
   sed -i '11c\    m = MyApp.First' "$t"
   if [[ $k = *bad ]];then sed -i '11s/MyApp.First/Missing.Live/' "$t";fi
 fi
 case "$k" in
 static_bad) sed -i '12s/String.to_atom(System.get_env("KEY","pick"))/:pick/' "$t";;
 literal_bad) sed -i '13s/String.to_atom(System.get_env("FIELD","pick"))/:pick/' "$t";;
 unbounded) sed -i '11c\    m = String.to_atom(System.get_env("HANDLER","Elixir.MyApp.First"))' "$t";;
 list*) sed -i '12s/%{/[%{/;12s/})/}])/;13s/Application.fetch_env!(:my_app, :map)/List.first(Application.fetch_env!(:my_app, :map))/' "$t";;
 nested*) sed -i '12s/=> m/=> %{data: Missing.Noise, run: m}/;13s/mod = /mod = Map.fetch!(/;13s/$/, :run)/' "$t";;
 branch) sed -i '11c\    m = if System.get_env("NEXT"), do: MyApp.Second, else: MyApp.First' "$t";;
 late) sed -i '13a\    Application.put_env(:my_app, :map, %{String.to_atom(System.get_env("KEY","pick")) => Missing.Late})' "$t";;
 prior*) sed -i '12i\    Application.put_env(:my_app, :map, %{String.to_atom(System.get_env("KEY","pick")) => Missing.Prior})' "$t";;
 esac
done
for mode in native actor;do
 for k in "${cases[@]}";do
   pkg="$k-$mode-out"
   exn emit-rust "$k" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
   roles='[["main.ex",11,9,"Elixir.MyApp.First"]]'
   if [[ $k = copy ]];then roles='[["config.exs",2,23,"Elixir.MyApp.First"]]';fi
   if [[ $k = branch ]];then roles='[["main.ex",11,40,"Elixir.MyApp.Second"],["main.ex",11,60,"Elixir.MyApp.First"]]';fi
   jq -e --argjson roles "$roles" '
     [.[] | select(.config_receiver or .receiver_argument) |
      [(.file|split("/")[-1]),.line,.column,.atom]] | sort == $roles
   ' "$pkg/source-aliases.json"
   build_independent_program "$pkg"
   for field in pick another;do
     flag=()
     echo '{:ok, {:first, :atom}}' >expected
     if [[ $k = branch && $field = another ]];then
       echo '{:ok, {:second, :atom}}' >expected
       flag=(NEXT=1)
     fi
     for workers in 1 2 4;do
       env -i PATH=/unavailable "${flag[@]}" KEY="$field" FIELD="$field" EXN_WORKER_THREADS="$workers" "$pkg/target/debug/exnative-application" >actual 2>stderr
       test ! -s stderr
       diff -u expected actual
     done
   done
 done
 for k in "${bad[@]}";do
   if exn check "$k" "--$mode" --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr;then
     echo "accepted an invalid runtime key callback in $k for $mode" >&2
     exit 1
   fi
   case "$k" in
     copy_bad) path=':src' ;;
     static_bad|literal_bad) path=':map, key path [:pick]' ;;
     nested_bad) path=':map, key path [<computed>, :run]' ;;
     *) path=':map, key path [<computed>]' ;;
   esac
   if [[ $k = unbounded ]];then
     sed "s|config/runtime.exs|An application write|;s/:directory)/$path)/" expected-unbounded-directory >expected
   else
     sed "s/MyApp.Handler/Missing.Live/g;s/:handler)/$path)/" expected-config-error >expected
   fi
   tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
   diff -u expected actual
 done
done
)
