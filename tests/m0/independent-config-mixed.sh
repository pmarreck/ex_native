# One list position can receive either a module atom or a pair. Only
# the selected arm is a receiver, even with identical names as data.
(
mkdir config-mixed
cp expected-config-error expected-unbounded-directory config-mixed/
cd config-mixed
cases=(mixed reverse same raw ignore atom_only cond branch nested many key bound)
for k in "${cases[@]}" atom_bad pair_bad unbounded key_bad;do
 mkdir "$k"
 cp -R ../config-written-pairs/arm_pair/{config,lib,mix.exs} "$k/"
 t="$k/lib/main.ex"
 sed -i '10s/{:x, %{callback: MyApp.Second, next: MyApp.Second, retries: 3, label: MyApp.First}}/MyApp.Second/
 15i\      [mod | _] when is_atom(mod) -> IO.inspect(apply(mod, :run, [:atom]))' "$t"
 grep -Fq 'do: MyApp.Second, else:' "$t"
 case "$k" in
   reverse) sed -i '10s/do: MyApp.Second, else: \(.*\)/do: \1, else: MyApp.Second/' "$t" ;;
   same) sed -i '10s/do: MyApp.Second/do: MyApp.First/' "$t" ;;
   raw) sed -i '10s/do: MyApp.Second/do: :"Elixir.MyApp.Second"/' "$t" ;;
   ignore) sed -i '10s/do: MyApp.Second/do: Missing.Ignore/;15d' "$t" ;;
   atom_only) sed -i '10s/callback: MyApp.First/callback: Missing.Ignore/;14d' "$t" ;;
   cond) sed -i '10s/if System.get_env("NEXT"), do: MyApp.Second, else: \(.*\)/cond do\n      System.get_env("NEXT") -> MyApp.Second\n      true -> \1\n    end/' "$t" ;;
   branch) sed -i '10s/if System.get_env("NEXT"), do: MyApp.Second, else: \(.*\)/case System.get_env("NEXT") do\n      nil -> \1\n      _ -> MyApp.Second\n    end/' "$t" ;;
   nested) sed -i '10s/do: MyApp.Second/do: (if System.get_env("OTHER"), do: MyApp.First, else: MyApp.Second)/' "$t" ;;
   many) sed -i '11s/\[p\]/[{:x, %{callback: Missing.Unused, next: MyApp.Second, retries: 3, label: MyApp.First}}, p]/;14,15s/\[/[_, /' "$t" ;;
   bound) sed -i '10s/{:x, /{MyApp.key(), /;9i\  def key(), do: :x' "$t" ;;
   key|key_bad)
     sed -i '10s/{:x, /{String.to_atom(System.get_env("KEY", "x")), /' "$t"
     if [[ $k = key_bad ]];then sed -i '10s/callback: MyApp.First/callback: Missing.Live/' "$t";fi ;;
   atom_bad) sed -i '10s/do: MyApp.Second/do: Missing.Live/' "$t" ;;
   pair_bad) sed -i '10s/callback: MyApp.First/callback: Missing.Live/' "$t" ;;
   unbounded) sed -i '10s/do: MyApp.Second/do: String.to_atom(System.get_env("HANDLER", "Elixir.MyApp.Second"))/' "$t" ;;
 esac
done
for mode in native actor;do
 for k in "${cases[@]}";do
   pkg="$k-$mode-out"
   exn emit-rust "$k" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
   choices=(base next)
   case "$k" in
     mixed|many) roles='[[10,40,"Elixir.MyApp.Second"],[10,77,"Elixir.MyApp.First"]]' ;;
     reverse) roles='[[10,57,"Elixir.MyApp.First"],[10,130,"Elixir.MyApp.Second"]]' ;;
     same) roles='[[10,40,"Elixir.MyApp.First"],[10,76,"Elixir.MyApp.First"]]' ;;
     raw) roles='[[10,87,"Elixir.MyApp.First"]]' ;;
     ignore) roles='[[10,79,"Elixir.MyApp.First"]]' ;;
     atom_only) roles='[[10,40,"Elixir.MyApp.Second"]]' ;;
     cond) roles='[[11,33,"Elixir.MyApp.Second"],[12,32,"Elixir.MyApp.First"]]' ;;
     branch) roles='[[11,31,"Elixir.MyApp.First"],[12,12,"Elixir.MyApp.Second"]]' ;;
     nested) choices+=(other);roles='[[10,73,"Elixir.MyApp.First"],[10,92,"Elixir.MyApp.Second"],[10,130,"Elixir.MyApp.First"]]' ;;
     bound) roles='[[11,40,"Elixir.MyApp.Second"],[11,86,"Elixir.MyApp.First"]]' ;;
     key) choices+=(alternate);roles='[[10,40,"Elixir.MyApp.Second"],[10,117,"Elixir.MyApp.First"]]' ;;
     *) exit 1 ;;
   esac
   jq -e --argjson roles "$roles" '
     [.[] | select(.config_receiver or .receiver_argument) |
      [(.file|split("/")[-1]),.line,.column,.atom]] | sort == ($roles | map(["main.ex"] + .))
   ' "$pkg/source-aliases.json"
   build_independent_program "$pkg"
   for choice in "${choices[@]}";do
     flag=()
     case "$choice" in
       next) flag=(NEXT=1) ;;
       other) flag=(NEXT=1 OTHER=1) ;;
       alternate) flag=(KEY=y) ;;
     esac
     case "$k:$choice" in
       ignore:next|atom_only:base) echo ':noise' ;;
       same:next|nested:other) echo '{:ok, {:first, :atom}}' ;;
       reverse:next) echo '{:ok, {:first, :copied}}' ;;
       reverse:base|*:next) echo '{:ok, {:second, :atom}}' ;;
       *) echo '{:ok, {:first, :copied}}' ;;
     esac >expected
     for workers in 1 2 4;do
       env -i PATH=/unavailable "${flag[@]}" EXN_WORKER_THREADS="$workers" "$pkg/target/debug/exnative-application" >actual 2>stderr
       test ! -s stderr
       diff -u expected actual
     done
   done
 done
 for k in atom_bad pair_bad unbounded key_bad;do
   if exn check "$k" "--$mode" --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr;then
     echo "accepted an invalid mixed row in $k for $mode" >&2
     exit 1
   fi
   case "$k" in
     atom_bad) sed 's/MyApp.Handler/Missing.Live/g;s/:handler)/:map)/' expected-config-error ;;
     pair_bad) sed 's/MyApp.Handler/Missing.Live/g;s/:handler)/:map, key path [:x, :callback])/' expected-config-error ;;
     key_bad) sed 's/MyApp.Handler/Missing.Live/g;s/:handler)/:map, key path [:callback])/' expected-config-error ;;
     unbounded) sed 's|config/runtime.exs|An application write|;s/:directory)/:map)/' expected-unbounded-directory ;;
   esac >expected
   tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
   diff -u expected actual
 done
done
)
