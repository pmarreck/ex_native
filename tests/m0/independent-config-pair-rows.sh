# Keep the key and physical position of a keyword pair through tuple
# destructuring. An equal atom elsewhere must stay ordinary data.
(
mkdir config-pair-rows
cp expected-config-error expected-unbounded-directory config-pair-rows/
cd config-pair-rows
cases=(direct bound second duplicate last head list_key get dot first same)
for k in "${cases[@]}";do
 mkdir -p "$k"/{config,lib}
 cp ../configured-handler/mix.exs "$k/"
 t="$k/lib/main.ex";cfg="$k/config/config.exs"
 cat >"$cfg" <<'EX'
import Config
config :my_app, :map, [{:x, %{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First}}]
EX
 cat >"$t" <<'EX'
defmodule MyApp.First do
  def run(label), do: {:ok, {:first, label}}
end
defmodule MyApp.Second do
  def run(label), do: {:ok, {:second, label}}
end
defmodule MyApp do
  def copied do
    opts = Application.fetch_env!(:my_app, :map)
    [{:x, %{callback: mod}} | _] = opts
    IO.inspect(apply(mod, :run, [:copied]))
  end
end
EX
 case "$k" in
 bound)sed -i 's/\[{:x, %{callback: mod}} | _\] = opts/[{:x, entry} | _] = opts\n    mod = Map.fetch!(entry, :callback)/' "$t";;
 second|duplicate|last)
 sed -i '2s/\[/[{:z, %{callback: Missing.Noise, next: MyApp.Second, retries: 3, label: MyApp.First}}, /' "$cfg"
 if [[ $k = duplicate ]];then sed -i 's/{:z,/{:x,/' "$cfg";fi
 if [[ $k = last ]];then sed -i 's/\[{:x, %{callback: mod}} | _\] = opts/{:x, %{callback: mod}} = List.last(opts)/' "$t";else sed -i 's/\[{:x,/[_, {:x,/' "$t";fi;;
 head)sed -i 's/\[{:x, %{callback: mod}} | _\] = opts/{:x, %{callback: mod}} = hd(opts)/' "$t";;
 list_key)sed -i 's/\[{:x, %{callback: mod}} | _\] = opts/[x: %{callback: mod}] = opts/' "$t";;
 get)sed -i 's/\[{:x, %{callback: mod}} | _\] = opts/mod = Map.fetch!(Keyword.fetch!(opts, :x), :callback)/' "$t";;
 dot)sed -i 's/\[{:x, %{callback: mod}} | _\] = opts/{:x, item} = hd(opts)\n    mod = item.callback/' "$t";;
 first|same)
   sed -i '2s/]$/, {:x, %{callback: Missing.Noise, next: MyApp.Second, retries: 3, label: MyApp.First}}]/' "$cfg"
   if [[ $k = same ]];then sed -i 's/Missing.Noise/MyApp.First/' "$cfg";fi;;
 esac
 cp -R "$k" "$k-missing"
 sed -i '2s/callback: MyApp.First/callback: Missing.Live/' "$k-missing/config/config.exs"
done
for mode in native actor;do
 for k in "${cases[@]}";do
   pkg="$k-$mode-out"
   exn emit-rust "$k" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
   roles='[["config.exs",2,41,"Elixir.MyApp.First"]]'
   case "$k" in
     second|last|duplicate) roles='[["config.exs",2,127,"Elixir.MyApp.First"]]' ;;
   esac
   jq -e --argjson roles "$roles" '
     [.[] | select(.config_receiver or .receiver_argument) |
      [(.file|split("/")[-1]),.line,.column,.atom]] | sort == $roles
   ' "$pkg/source-aliases.json"
   build_independent_program "$pkg"
   echo '{:ok, {:first, :copied}}' >expected
   for workers in 1 2 4;do
     env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" "$pkg/target/debug/exnative-application" >actual 2>stderr
     test ! -s stderr
     diff -u expected actual
   done
 done
 for k in "${cases[@]/%/-missing}";do
   if exn check "$k" "--$mode" --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr;then
     echo "accepted an invalid keyword row in $k for $mode" >&2
     exit 1
   fi
   sed 's/MyApp.Handler/Missing.Live/g;s/:handler)/:map, key path [:x, :callback])/' expected-config-error >expected
   tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
   diff -u expected actual
 done
done
)
