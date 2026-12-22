# A saved list keeps the rows from its getter even if the application
# deletes or replaces the setting before writing that list back.
(
mkdir config-refill
cp expected-config-error config-refill/
cd config-refill
cases=(refill inline saved ignored conditional initial restore_old chain overwritten restore_saved raw duplicate)
for k in "${cases[@]}" bad hidden_bad chain_bad;do
 mkdir "$k"
 cp -R ../config-written-pairs/view_default/{config,lib,mix.exs} "$k/"
 t="$k/lib/main.ex";cfg="$k/config/config.exs"
 sed -i '10d;13d;15d;12a\    Application.put_env(:my_app, :map, opts)\n    opts = Application.fetch_env!(:my_app, :map)' "$t"
 case "$k" in
 chain|chain_bad)sed -i '14i\    Application.delete_env(:my_app, :map)\n    Application.put_env(:my_app, :map, opts)\n    opts = Application.fetch_env!(:my_app, :map)' "$t"
 if [[ $k = chain_bad ]];then sed -i 's/next: MyApp.First/next: Missing.Live/' "$t";fi;;
 overwritten)sed -i '12a\    Application.put_env(:my_app, :map, [{:x, %{callback: Missing.Other, next: MyApp.Second, retries: 3, label: MyApp.First}}])
 s/next: MyApp.First/next: Missing.Ignore/' "$t";;
 restore_saved)sed -i '12i\    Application.put_env(:my_app, :map, [{:x, %{callback: Missing.Other, next: Missing.Ignore, retries: 3, label: MyApp.First}}])' "$t";;
 hidden_bad)sed -i '10d' "$t";sed -i 's/Missing.OldNoise/Missing.Live/' "$cfg";;
 raw)sed -i 's/next: MyApp.First/next: :"Elixir.MyApp.First"/' "$t";;
 duplicate)sed -i '11s/\[{:x/[{:x, %{callback: MyApp.First, next: Missing.Ignore, retries: 3, label: MyApp.Second}}, {:x/;14s/\[/[_, /' "$t";;
 inline)sed -i '11s/opts = \(.*\)/Application.put_env(:my_app, :map, \1)/;12d' "$t";;
 saved)sed -i '10i\    previous = Application.fetch_env!(:my_app, :map)
 14i\    [{_, %{callback: old}} | _] = previous\n    IO.inspect(apply(old, :run, [:old]))' "$t";;
 bad)sed -i 's/next: MyApp.First/next: Missing.Live/' "$t";sed -i 's/Missing.OldNoise/MyApp.Second/' "$cfg";;
 ignored)sed -i '10d;s/next: MyApp.First/next: Missing.Ignore/' "$t";sed -i 's/Missing.OldNoise/MyApp.Second/' "$cfg";;
 conditional)sed -i '10s/    Application/    if System.get_env("NEXT"), do: :ok, else: Application/' "$t";sed -i 's/Missing.OldNoise/MyApp.Second/' "$cfg";;
 initial)sed -i 's/Missing.OldNoise/MyApp.Second/' "$cfg";;
 restore_old)sed -i '10,11c\    opts = Application.fetch_env!(:my_app, :map)\n    Application.delete_env(:my_app, :map)' "$t";sed -i 's/Missing.OldNoise/MyApp.Second/' "$cfg";;
 esac
done
for mode in native actor;do
 for k in "${cases[@]}";do
   pkg="$k-$mode-out"
   exn emit-rust "$k" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
   choices=(base)
   case "$k" in
     refill|initial|chain|restore_saved) roles='[["main.ex",11,89,"Elixir.MyApp.First"]]' ;;
     inline) roles='[["main.ex",11,117,"Elixir.MyApp.First"]]' ;;
     saved) roles='[["config.exs",2,41,"Elixir.MyApp.Second"],["main.ex",12,89,"Elixir.MyApp.First"]]' ;;
     ignored|restore_old) roles='[["config.exs",2,61,"Elixir.MyApp.Second"]]' ;;
     conditional) choices+=(next);roles='[["config.exs",2,61,"Elixir.MyApp.Second"],["main.ex",11,89,"Elixir.MyApp.First"]]' ;;
     overwritten) roles='[["main.ex",13,79,"Elixir.MyApp.Second"]]' ;;
     raw) roles='[]' ;;
     duplicate) roles='[["main.ex",11,176,"Elixir.MyApp.First"]]' ;;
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
     case "$k:$choice" in
       ignored:*|restore_old:*|overwritten:*|conditional:next) echo '{:ok, {:second, :copied}}' ;;
       saved:*) echo '{:ok, {:second, :old}}';echo '{:ok, {:first, :copied}}' ;;
       *) echo '{:ok, {:first, :copied}}' ;;
     esac >expected
     for workers in 1 2 4;do
       env -i PATH=/unavailable "${flag[@]}" EXN_WORKER_THREADS="$workers" "$pkg/target/debug/exnative-application" >actual 2>stderr
       test ! -s stderr
       diff -u expected actual
     done
   done
 done
 for k in bad hidden_bad chain_bad;do
   if exn check "$k" "--$mode" --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr;then
     echo "accepted an invalid restored row in $k for $mode" >&2
     exit 1
   fi
   sed 's/MyApp.Handler/Missing.Live/g;s/:handler)/:map, key path [:x, :next])/' expected-config-error >expected
   tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
   diff -u expected actual
 done
done
)
