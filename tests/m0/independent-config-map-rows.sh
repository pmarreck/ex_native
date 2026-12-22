# A list of maps can repeat a field name and even its value. The
# selected position must survive both a helper and an application write.
(
mkdir config-map-rows
cp expected-config-error expected-unbounded-directory config-map-rows/
cd config-map-rows
cases=(one repeated second last tailhead nested helper written conditional computed)
for k in "${cases[@]}";do
 mkdir -p "$k"/{config,lib}
 cp ../configured-handler/mix.exs "$k/"
 t="$k/lib/main.ex";cfg="$k/config/config.exs"
 cat >"$cfg" <<'EX'
import Config
config :my_app, :map, [%{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First}]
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
    [%{callback: mod} | _] = opts
    IO.inspect(apply(mod, :run, [:copied]))
  end
end
EX
 case "$k" in
   one) ;;
   repeated) sed -i '2s/}]$/}, %{callback: MyApp.First, next: Missing.Noise, retries: 3, label: MyApp.First}]/' "$cfg";;
   second|last|tailhead)
     sed -i '2s/\[/[%{callback: Missing.Noise, next: MyApp.Second, retries: 3, label: MyApp.First}, /' "$cfg"
     case "$k" in
       second) sed -i 's/\[%{callback: mod} | _\] = opts/[_, %{callback: mod} | _] = opts/' "$t";;
       last) sed -i 's/\[%{callback: mod} | _\] = opts/mod = Map.fetch!(List.last(opts), :callback)/' "$t";;
       tailhead) sed -i 's/\[%{callback: mod} | _\] = opts/[_ | rest] = opts\n    [%{callback: mod} | _] = rest/' "$t";;
     esac;;
   nested)
     sed -i '2s/%{callback: MyApp.First/%{inner: %{callback: MyApp.First}/' "$cfg"
     sed -i 's/%{callback: mod}/%{inner: %{callback: mod}}/' "$t";;
   helper)
     sed -i '/^  def copied/i\  def take([head | _]), do: head
s/\[%{callback: mod} | _\] = opts/mod = Map.fetch!(take(opts), :callback)/' "$t";;
   written|conditional)
     sed -i '/^    opts =/i\    Application.put_env(:my_app, :map, [%{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First}])' "$t"
     if [[ $k = written ]];then
       sed -i '2s/MyApp.First/Missing.Noise/' "$cfg"
     else
       sed -i '2s/MyApp.First/MyApp.Second/' "$cfg"
       sed -i '/^    Application.put_env/{s/^    /    if System.get_env("NEXT"), do: :ok, else: /;}' "$t"
     fi;;
   computed)
     sed -i '/^    \[%{callback/c\    [entry | _] = opts\n    key = if System.get_env("NEXT"), do: :next, else: :callback\n    mod = Map.fetch!(entry, key)' "$t";;
 esac
 cp -R "$k" "$k-missing"
 case "$k" in
   written|conditional) sed -i 's/callback: MyApp.First/callback: Missing.Live/' "$k-missing/lib/main.ex";;
   *) sed -i '2s/callback: MyApp.First/callback: Missing.Live/' "$k-missing/config/config.exs";;
 esac
done
cp -R written unrestricted
sed -i 's/callback: MyApp.First/callback: String.to_atom(System.get_env("HANDLER", "Elixir.MyApp.First"))/' unrestricted/lib/main.ex
cp -R conditional old-missing
sed -i '2s/callback: MyApp.Second/callback: Missing.Live/' old-missing/config/config.exs
cp -R computed key-missing
sed -i '2s/next: MyApp.Second/next: Missing.Live/' key-missing/config/config.exs
# A later literal key wins over a computed key. A missing alias or
# unbounded value under the replaced key must never supply the callback.
writes=(dynamic ordered first_two last_two empty_start captured)
for k in "${writes[@]}";do
  mkdir "$k";cp -R written/{config,lib,mix.exs} "$k/"
  t="$k/lib/main.ex"
  case "$k" in
    dynamic|ordered)
      sed -i '/Application.put_env/i\    k = String.to_atom(System.get_env("FIELD", "callback"))
s/callback: MyApp.First/k => MyApp.First/' "$t"
      if [[ $k = ordered ]];then
        sed -i 's/k => MyApp.First/k => Missing.Noise, callback: MyApp.First/' "$t"
      fi;;
    first_two) sed -i '/Application.put_env/s/}])/}, %{callback: MyApp.First, next: Missing.Extra, retries: 3, label: MyApp.First}])/' "$t";;
    last_two)
      sed -i '/Application.put_env/s/\[/[%{callback: Missing.Extra, next: MyApp.Second, retries: 3, label: MyApp.First}, /;s/\[%{callback: mod} | _\] = opts/mod = Map.fetch!(List.last(opts), :callback)/' "$t";;
    empty_start) sed -i '2cconfig :my_app, :map, []' "$k/config/config.exs";;
    captured) sed -i '/^  def copied/i\  def store(items), do: Application.put_env(:my_app, :map, items)
s/Application.put_env(:my_app, :map, \[/store([/' "$t";;
  esac
  cp -R "$k" "$k-missing"
  sed -i 's/callback: MyApp.First/callback: Missing.Live/;s/k => MyApp.First/k => Missing.Live/' "$k-missing/lib/main.ex"
done
cp -R dynamic unrestricted-key
sed -i 's/k => MyApp.First/k => String.to_atom(System.get_env("HANDLER", "Elixir.MyApp.First"))/' unrestricted-key/lib/main.ex
cases+=("${writes[@]}")
for mode in native actor;do
 for k in "${cases[@]}";do
   pkg="$k-$mode-out"
   exn emit-rust "$k" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
   roles='[["config.exs",2,36,"Elixir.MyApp.First"]]'
   case "$k" in
     second|last|tailhead) roles='[["config.exs",2,116,"Elixir.MyApp.First"]]' ;;
     nested) roles='[["config.exs",2,45,"Elixir.MyApp.First"]]' ;;
     computed) roles='[["config.exs",2,36,"Elixir.MyApp.First"],["config.exs",2,55,"Elixir.MyApp.Second"]]' ;;
     dynamic) roles='[["main.ex",10,48,"Elixir.MyApp.First"]]' ;;
     ordered) roles='[["main.ex",10,73,"Elixir.MyApp.First"]]' ;;
     captured) roles='[["main.ex",10,24,"Elixir.MyApp.First"]]' ;;
     last_two) roles='[["main.ex",9,133,"Elixir.MyApp.First"]]' ;;
     written|first_two|empty_start) roles='[["main.ex",9,53,"Elixir.MyApp.First"]]' ;;
     conditional) roles='[["config.exs",2,36,"Elixir.MyApp.Second"],["main.ex",9,95,"Elixir.MyApp.First"]]' ;;
   esac
   jq -e --argjson roles "$roles" '
     [.[] | select(.config_receiver or .receiver_argument) |
      [(.file|split("/")[-1]),.line,.column,.atom]] | sort == $roles
   ' "$pkg/source-aliases.json"
   build_independent_program "$pkg"
   for choice in first second;do
     flag=()
     if [[ $choice = second ]];then
       [[ $k = computed || $k = conditional ]] || continue
       flag=(NEXT=1)
     fi
     printf '{:ok, {:%s, :copied}}\n' "$choice" >expected
     for workers in 1 2 4;do
       env -i PATH=/unavailable "${flag[@]}" EXN_WORKER_THREADS="$workers" "$pkg/target/debug/exnative-application" >actual 2>stderr
       test ! -s stderr
       diff -u expected actual
     done
   done
 done
 for k in "${cases[@]/%/-missing}" old-missing key-missing unrestricted unrestricted-key;do
   if exn check "$k" "--$mode" --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr;then
     echo "accepted an invalid map row in $k for $mode" >&2
     exit 1
   fi
   key=:callback
   case "$k" in
     nested-missing) key=':inner, :callback' ;;
     key-missing) key=:next ;;
   esac
   if [[ $k = unrestricted || $k = unrestricted-key ]];then
     sed 's|config/runtime.exs|An application write|;s/:directory)/:map, key path [:callback])/' expected-unbounded-directory >expected
   else
     sed "s/MyApp.Handler/Missing.Live/g;s/:handler)/:map, key path [$key])/" expected-config-error >expected
   fi
   tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
   diff -u expected actual
 done
done
)
