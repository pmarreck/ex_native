# A computed field can forward a setting or one selected subfield.
# Keep the original read, and the previous map only on a skipped write.
(
mkdir config-incoming
cp expected-config-error expected-unbounded-directory config-incoming/
cd config-incoming
prior=../config-backup/field
cases=(copy copy_late field_copy copy_skip maybe_order cycle direct unset)
bad=(order_bad copy_bad field_bad cycle_bad copy_skip_bad)
for k in "${cases[@]}" "${bad[@]}";do
 mkdir "$k";cp -r "$prior/"{config,lib,mix.exs} "$k/"
 t=$k/lib/main.ex;cfg=$k/config/config.exs
 sed -i '2,$d' "$cfg"
 echo 'config :my_app, :map, %{pick: Missing.Old, data: MyApp.First}' >>"$cfg"
 sed -i '8i\  def key(), do: :pick
 10,11c\    Application.put_env(:my_app, :map, %{MyApp.key() => MyApp.First, data: MyApp.First})\n    mod = Map.fetch!(Application.fetch_env!(:my_app, :map), :pick)' "$t"
 case "$k" in
 order*|maybe_order)
   sed -i '11s/MyApp.key() => MyApp.First, data: MyApp.First/:pick => MyApp.Second, MyApp.key() => MyApp.First/' "$t"
   if [[ $k = maybe_order ]];then sed -i '11s/MyApp.key()/String.to_atom(System.get_env("KEY", "pick"))/' "$t";fi
   if [[ $k = order_bad ]];then sed -i '11s/MyApp.First/Missing.Live/' "$t";fi;;
 copy*|field*)
   echo 'config :my_app, :src, MyApp.First' >>"$cfg"
   sed -i '11i\    m = Application.fetch_env!(:my_app, :src)
   11s/MyApp.key() => MyApp.First, data: MyApp.First/MyApp.key() => m/' "$t"
   if [[ $k = field* ]];then
     sed -i '3s/MyApp.First/%{run: MyApp.First, data: Missing.Noise}/' "$cfg"
     sed -i '11s/= Application.fetch_env!(:my_app, :src)/= Map.fetch!(Application.fetch_env!(:my_app, :src), :run)/' "$t"
   fi
   if [[ $k = copy_skip* ]];then
     sed -i '12s/    Application/    if System.get_env("NEXT"), do: Application/;12s/$/, else: :ok/' "$t"
     if [[ $k = copy_skip ]];then sed -i '2s/Missing.Old/MyApp.Second/' "$cfg";fi
   elif [[ $k = *_bad ]];then sed -i '3s/MyApp.First/Missing.Live/' "$cfg";fi
   if [[ $k = copy_late ]];then sed -i '12a\    Application.put_env(:my_app, :src, Missing.Late)' "$t";fi;;
 unset)
   sed -i '11,12c\    mod = Keyword.fetch!(Application.get_env(:my_app, :unset, [pick: MyApp.First]), :pick)' "$t"
   ;;
 cycle*|direct)
   sed -i '2d' "$cfg";sed -i '11,13c\    if System.get_env("NEXT"), do: Application.put_env(:my_app, :h, MyApp.Second), else: :ok\n    if System.get_env("OTHER"), do: Application.put_env(:my_app, :backup, MyApp.Second), else: :ok\n    IO.inspect(apply(Application.get_env(:my_app, :h, Application.get_env(:my_app, :backup, MyApp.First)), :run, [:atom]))' "$t"
   if [[ $k = cycle* ]];then sed -i '13a\    IO.inspect(apply(Application.get_env(:my_app, :backup, Application.get_env(:my_app, :h, MyApp.First)), :run, [:second]))' "$t";fi
   if [[ $k = cycle_bad ]];then sed -i '14s/MyApp.First/Missing.Live/' "$t";fi;;
 esac
done
for mode in native actor;do
 for k in "${cases[@]}";do
   pkg="$k-$mode-out"
   exn emit-rust "$k" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
   choices=(base)
   case "$k" in
     copy|copy_late) roles='[["config.exs",3,23,"Elixir.MyApp.First"]]' ;;
     field_copy) roles='[["config.exs",3,30,"Elixir.MyApp.First"]]' ;;
     copy_skip) choices+=(next);roles='[["config.exs",2,31,"Elixir.MyApp.Second"],["config.exs",3,23,"Elixir.MyApp.First"]]' ;;
     maybe_order) choices+=(other);roles='[["main.ex",11,51,"Elixir.MyApp.Second"],["main.ex",11,114,"Elixir.MyApp.First"]]' ;;
     direct) choices+=(next other);roles='[["main.ex",11,69,"Elixir.MyApp.Second"],["main.ex",12,75,"Elixir.MyApp.Second"],["main.ex",13,93,"Elixir.MyApp.First"]]' ;;
     cycle) choices+=(next other);roles='[["main.ex",11,69,"Elixir.MyApp.Second"],["main.ex",12,75,"Elixir.MyApp.Second"],["main.ex",13,93,"Elixir.MyApp.First"],["main.ex",14,93,"Elixir.MyApp.First"]]' ;;
     unset)
       roles='[]'
       jq -e 'any(.[]; .source.line == 11 and .source.column == 70)' "$pkg/source-map.json"
       jq -e 'any(.[]; .line == 11 and .column == 70 and .atom == "Elixir.MyApp.First" and .role == "value")' "$pkg/source-aliases.json" ;;

     *) exit 1 ;;
   esac
   jq -e --argjson roles "$roles" '
     [.[] | select(.config_receiver or .receiver_argument) |
      [(.file|split("/")[-1]),.line,.column,.atom]] | sort == $roles
   ' "$pkg/source-aliases.json"
   build_independent_program "$pkg"
   for choice in "${choices[@]}";do
     flag=()
     if [[ $choice = next ]];then flag=(NEXT=1);fi
     if [[ $choice = other ]];then flag=(KEY=other OTHER=1);fi
     {
       case "$k:$choice" in
         cycle:base) printf '%s\n' '{:ok, {:first, :atom}}' '{:ok, {:first, :second}}' ;;
         cycle:*) printf '%s\n' '{:ok, {:second, :atom}}' '{:ok, {:second, :second}}' ;;
         copy_skip:base|maybe_order:other|direct:next|direct:other) echo '{:ok, {:second, :atom}}' ;;
         *) echo '{:ok, {:first, :atom}}' ;;
       esac
     } >expected
     for workers in 1 2 4;do
       env -i PATH=/unavailable "${flag[@]}" EXN_WORKER_THREADS="$workers" "$pkg/target/debug/exnative-application" >actual 2>stderr
       test ! -s stderr
       diff -u expected actual
     done
   done
 done
 for k in "${bad[@]}";do
   if exn check "$k" "--$mode" --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr;then
     echo "accepted an invalid computed map callback in $k for $mode" >&2
     exit 1
   fi
   case "$k" in
     copy_bad) path=':src' ;;
     field_bad) path=':src, key path [:run]' ;;
     order_bad|copy_skip_bad) path=':map, key path [:pick]' ;;
     cycle_bad) path=':h' ;;
     *) exit 1 ;;
   esac
   name=Missing.Live
   if [[ $k = copy_skip_bad ]];then name=Missing.Old;fi
   sed "s/MyApp.Handler/$name/g;s/:handler)/$path)/" expected-config-error >expected
   tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
   diff -u expected actual
 done
done
)
