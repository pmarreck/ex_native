# A conditional write can leave a setting unset. Check precisely which
# default can supply the module, including nested reads and ordinary data.
(
mkdir config-absent
cp expected-config-error expected-unbounded-directory config-absent/
cd config-absent
prior=../config-scalars/direct
cases=(absent present always runtime unused helper zero raw late once erlang boot required required_bad choice mixed mirror mirror_hidden)
bad=(bad optional volatile bad_helper bad_zero boot_bad boot_dynamic choice_bad mixed_bad mirror_bad)
for k in "${cases[@]}" "${bad[@]}";do
 mkdir "$k";cp -r "$prior/"{config,lib,mix.exs} "$k/"
 t=$k/lib/main.ex;cfg=$k/config/config.exs
 sed -i '3d' "$cfg"
 sed -i '10c\    if System.get_env("NEXT"), do: Application.put_env(:my_app, :h, MyApp.Second), else: :ok' "$t"
 case "$k" in
  absent) ;;
  bad|present|always|runtime|optional|unused)
    sed -i '11s/MyApp.First/Missing.Fallback/' "$t"
    case "$k" in
      present)echo 'config :my_app, :h, MyApp.First' >>"$cfg" ;;
      always)sed -i '10c\    Application.put_env(:my_app, :h, MyApp.Second)' "$t";;
      runtime)
        cat >"$k/config/runtime.exs" <<'EX'
import Config
config :my_app, :h, MyApp.First
EX
        ;;
      optional)
        cat >"$k/config/runtime.exs" <<'EX'
import Config
if System.get_env("OTHER"), do: config(:my_app, :h, MyApp.First), else: :ok
EX
        ;;
      unused)sed -i '12i\    IO.inspect(mod)\n    mod = MyApp.First' "$t";;
    esac;;
  volatile)sed -i '11s/MyApp.First/String.to_atom(System.get_env("HANDLER", "Elixir.MyApp.First"))/' "$t";;
  helper|bad_helper)
   sed -i '9i\  def read(fallback), do: Application.get_env(:my_app, :h, fallback)
   11s/Application.get_env(:my_app, :h, MyApp.First)/read(MyApp.First)/' "$t"
   if [[ $k = bad_helper ]];then sed -i '12s/MyApp.First/Missing.Fallback/' "$t";fi;;
  zero|bad_zero)
   sed -i '9i\  def read(), do: Application.get_env(:my_app, :h, MyApp.First)
   11s/Application.get_env(:my_app, :h, MyApp.First)/read()/' "$t"
   if [[ $k = bad_zero ]];then sed -i '9s/MyApp.First/Missing.Fallback/' "$t";fi;;
  raw)sed -i '11s/MyApp.First/:"Elixir.MyApp.First"/' "$t";;
  late)sed -i '10d;11a\    Application.put_env(:my_app, :h, Missing.Late)' "$t";;
  once)sed -i '10d;11a\    Application.put_env(:my_app, :h, MyApp.Second)\n    IO.inspect(apply(Application.get_env(:my_app, :h, Missing.Ignore), :run, [:second]))' "$t";;
  erlang)sed -i '11s/Application.get_env/:application.get_env/' "$t";;
 boot*|required*)
 rt=$k/config/runtime.exs;sed -i '10d' "$t";printf 'import Config\nif System.get_env("NEXT"), do: config(:my_app, :h, MyApp.Second), else: :ok\n' >"$rt"
 if [[ $k = required* ]];then sed -i '2c\config :my_app, :h, MyApp.Second' "$rt";fi
 if [[ $k = *_bad ]];then sed -i '10s/MyApp.First/Missing.Fallback/' "$t";fi
 if [[ $k = boot_dynamic ]];then sed -i '10s/MyApp.First/String.to_atom(System.get_env("HANDLER", "Elixir.MyApp.First"))/' "$t";fi;;
 choice*|mixed*|mirror*)
 case "$k" in
  choice*)sed -i '11s/MyApp.First/if(System.get_env("OTHER"), do: MyApp.Second, else: MyApp.First)/' "$t";;
  mixed*)sed -i '12i\    if System.get_env("NEXT"), do: IO.inspect(apply(Application.fetch_env!(:my_app, :h), :run, [:second])), else: :ok' "$t";;
  mirror*)echo 'config :my_app, :backup, MyApp.First' >>"$cfg";sed -i '11s/MyApp.First/Application.fetch_env!(:my_app, :backup)/' "$t";;
 esac
 if [[ $k = mirror_hidden ]];then echo 'config :my_app, :h, MyApp.Second' >>"$cfg";sed -i '3s/MyApp.First/Missing.Ignore/' "$cfg";fi
 if [[ $k = *_bad ]];then sed -i '11s/MyApp.First/Missing.Fallback/' "$t";sed -i '3s/MyApp.First/Missing.Fallback/' "$cfg";fi;;
  *)exit 1;;
 esac

done
for mode in native actor;do
 for k in "${cases[@]}";do
   pkg="$k-$mode-out"
   exn emit-rust "$k" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
   choices=(base next)
   case "$k" in
     absent|mixed) roles='[["main.ex",10,69,"Elixir.MyApp.Second"],["main.ex",11,44,"Elixir.MyApp.First"]]' ;;
     present) roles='[["config.exs",3,21,"Elixir.MyApp.First"],["main.ex",10,69,"Elixir.MyApp.Second"]]' ;;
     always) roles='[["main.ex",10,38,"Elixir.MyApp.Second"]]' ;;
     runtime) roles='[["main.ex",10,69,"Elixir.MyApp.Second"],["runtime.exs",2,21,"Elixir.MyApp.First"]]' ;;
     unused) roles='[]' ;;
     helper) roles='[["main.ex",11,69,"Elixir.MyApp.Second"],["main.ex",12,16,"Elixir.MyApp.First"]]' ;;
     zero) roles='[["main.ex",9,52,"Elixir.MyApp.First"],["main.ex",11,69,"Elixir.MyApp.Second"]]' ;;
     raw) roles='[["main.ex",10,69,"Elixir.MyApp.Second"]]' ;;
     late) roles='[["main.ex",10,44,"Elixir.MyApp.First"]]' ;;
     once) roles='[["main.ex",10,44,"Elixir.MyApp.First"],["main.ex",11,38,"Elixir.MyApp.Second"]]' ;;
     erlang) roles='[["main.ex",10,69,"Elixir.MyApp.Second"],["main.ex",11,45,"Elixir.MyApp.First"]]' ;;
     boot) roles='[["main.ex",10,44,"Elixir.MyApp.First"],["runtime.exs",2,52,"Elixir.MyApp.Second"]]' ;;
     required|required_bad) roles='[["runtime.exs",2,21,"Elixir.MyApp.Second"]]' ;;
     choice) choices+=(other);roles='[["main.ex",10,69,"Elixir.MyApp.Second"],["main.ex",11,76,"Elixir.MyApp.Second"],["main.ex",11,96,"Elixir.MyApp.First"]]' ;;
     mirror) roles='[["config.exs",3,26,"Elixir.MyApp.First"],["main.ex",10,69,"Elixir.MyApp.Second"]]' ;;
     mirror_hidden) roles='[["config.exs",4,21,"Elixir.MyApp.Second"],["main.ex",10,69,"Elixir.MyApp.Second"]]' ;;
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
     {
       case "$k:$choice" in
         unused:base) echo 'Missing.Fallback' ;;
         unused:next) echo 'MyApp.Second' ;;
         once:*|mixed:next) echo '{:ok, {:second, :second}}' ;;
       esac
       case "$k:$choice" in
         unused:*|late:*|once:*) echo '{:ok, {:first, :atom}}' ;;
         always:*|required:*|required_bad:*|mirror_hidden:*|*:next|choice:other) echo '{:ok, {:second, :atom}}' ;;
         *:base) echo '{:ok, {:first, :atom}}' ;;
         *) exit 1 ;;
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
     echo "accepted an invalid scalar callback in $k for $mode" >&2
     exit 1
   fi
   case "$k" in
     mirror_bad) sed 's/MyApp.Handler/Missing.Fallback/g;s/:handler)/:backup)/' expected-config-error ;;
     volatile|boot_dynamic) sed 's|config/runtime.exs|An application write|;s/:directory)/:h)/' expected-unbounded-directory ;;
     *) sed 's/MyApp.Handler/Missing.Fallback/g;s/:handler)/:h)/' expected-config-error ;;
   esac >expected
   tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
   diff -u expected actual
 done
done
)
