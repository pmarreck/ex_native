# Lookups on restored lists keep their own selection. A module can
# also arrive in one branch from a separate application setting.
(
mkdir config-forwarded
cp expected-config-error config-forwarded/
cd config-forwarded
prior=../config-mixed
cases=(duplicate control last named ignored same overwritten skipped replaced)
for k in "${cases[@]}" atom middle first_bad last_bad;do
 mkdir "$k";cp -R "$prior/mixed/"{mix.exs,config,lib} "$k/"
 t="$k/lib/main.ex";cfg="$k/config/config.exs"
 case "$k" in
 duplicate|control|last|middle|first_bad|last_bad)
 sed -i '10,17c\    Application.put_env(:my_app, :map, [{:x, %{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First}}, {:x, %{callback: Missing.Ignore, next: MyApp.Second, retries: 3, label: MyApp.First}}, {:x, %{callback: MyApp.Second, next: MyApp.Second, retries: 3, label: MyApp.First}}])\n    opts = Application.fetch_env!(:my_app, :map)\n    Application.put_env(:my_app, :map, opts)\n    opts = Application.fetch_env!(:my_app, :map)\n    %{callback: mod} = Keyword.get(opts, :x)\n    IO.inspect(apply(mod, :run, [:copied]))' "$t"
 if [[ $k = control ]];then sed -i '11,12d' "$t";fi
 if [[ $k = middle ]];then sed -i '10s/Missing.Ignore/Missing.Live/;14c\    [_, {_, %{callback: mod}} | _] = opts' "$t";elif [[ $k = first_bad ]];then sed -i '10s/callback: MyApp.First/callback: Missing.Live/' "$t";fi
 if [[ $k = last_bad ]];then sed -i '10s/callback: MyApp.Second/callback: Missing.Live/;14c\    {_, %{callback: mod}} = List.last(opts)' "$t";fi
 if [[ $k = last ]];then sed -i '14c\    {_, %{callback: mod}} = List.last(opts)' "$t";fi;;
 atom|named|ignored)
 echo 'config :my_app, :h, Missing.Live' >>"$cfg";sed -i '10s/do: MyApp.Second/do: Application.fetch_env!(:my_app, :h)/' "$t"
 if [[ $k = named ]];then sed -i 's/Missing.Live/MyApp.Second/' "$cfg";fi
 if [[ $k = ignored ]];then sed -i '15d' "$t";fi;;
 overwritten|replaced|skipped)
 echo 'config :my_app, :h, Missing.Live' >>"$cfg";sed -i '10s/do: MyApp.Second/do: Application.fetch_env!(:my_app, :h)/' "$t"
 if [[ $k = overwritten ]];then sed -i '11a\    Application.put_env(:my_app, :map, [MyApp.Second])' "$t";fi
 if [[ $k = replaced ]];then sed -i '10i\    Application.put_env(:my_app, :h, MyApp.Second)' "$t";fi
 if [[ $k = skipped ]];then sed -i '11s/\[p\]/[p, MyApp.Second]/;14,15s/\[/[_, /' "$t";fi;;
 same)
 sed -i '10s/if System.get_env("NEXT"), do: MyApp.Second, else: \(.*\)/cond do\n      System.get_env("NEXT") -> MyApp.First\n      System.get_env("OTHER") -> MyApp.First\n      true -> \1\n    end/' "$t";;
 esac
done
for mode in native actor;do
 for k in "${cases[@]}";do
   pkg="$k-$mode-out"
   exn emit-rust "$k" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
   choices=(base)
   case "$k" in
     duplicate|control) roles='[["main.ex",10,58,"Elixir.MyApp.First"]]' ;;
     last) roles='[["main.ex",10,229,"Elixir.MyApp.Second"]]' ;;
     overwritten) choices+=(next); roles='[["main.ex",12,41,"Elixir.MyApp.Second"]]' ;;
     replaced) choices+=(next); roles='[["main.ex",10,38,"Elixir.MyApp.Second"],["main.ex",11,100,"Elixir.MyApp.First"]]' ;;
     skipped) choices+=(next); roles='[["main.ex",11,44,"Elixir.MyApp.Second"]]' ;;
     named) choices+=(next); roles='[["config.exs",3,21,"Elixir.MyApp.Second"],["main.ex",10,100,"Elixir.MyApp.First"]]' ;;
     ignored) choices+=(next); roles='[["main.ex",10,100,"Elixir.MyApp.First"]]' ;;
     same) choices+=(next other);roles='[["main.ex",11,33,"Elixir.MyApp.First"],["main.ex",12,34,"Elixir.MyApp.First"],["main.ex",13,32,"Elixir.MyApp.First"]]' ;;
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
     if [[ $choice = other ]];then flag=(OTHER=1);fi
     case "$k:$choice" in
       last:base) echo '{:ok, {:second, :copied}}' ;;
       named:next|replaced:next|overwritten:*|skipped:*) echo '{:ok, {:second, :atom}}' ;;
       ignored:next) echo ':noise' ;;
       same:next|same:other) echo '{:ok, {:first, :atom}}' ;;
       *) echo '{:ok, {:first, :copied}}' ;;
     esac >expected
     for workers in 1 2 4;do
       env -i PATH=/unavailable "${flag[@]}" EXN_WORKER_THREADS="$workers" "$pkg/target/debug/exnative-application" >actual 2>stderr
       test ! -s stderr
       diff -u expected actual
     done
   done
 done
 for k in atom first_bad middle last_bad;do
   if exn check "$k" "--$mode" --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr;then
     echo "accepted an invalid forwarded row in $k for $mode" >&2
     exit 1
   fi
   case "$k" in
     atom) sed 's/MyApp.Handler/Missing.Live/g;s/:handler)/:h)/' expected-config-error ;;
     *) sed 's/MyApp.Handler/Missing.Live/g;s/:handler)/:map, key path [:x, :callback])/' expected-config-error ;;
   esac >expected
   tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
   diff -u expected actual
 done
done
)
