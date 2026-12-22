# A callback loaded from another setting keeps the value visible when
# it was read. The same spelling may also appear as an ordinary label.
(
mkdir config-scalars
cp expected-config-error expected-unbounded-directory config-scalars/
cd config-scalars
prior=../config-forwarded/named
cases=(after conditional bind readback helper boot drop hidden dead alternate explicit skipped first same before direct)
bad=(missing direct_missing live early undefined dynamic)
for k in "${cases[@]}" "${bad[@]}";do
 mkdir "$k";cp -r "$prior/"{config,lib,mix.exs} "$k/"
 t="$k/lib/main.ex";cfg="$k/config/config.exs"
 case "$k" in
 drop|missing|hidden|dead|alternate|undefined|explicit|dynamic|skipped|first|same|before|direct|direct_missing)
 sed -i '10s/Application.fetch_env!(:my_app, :h)/Application.get_env(:my_app, :h, MyApp.First)/' "$t"
 if [[ $k != hidden ]];then sed -i '10i\    Application.delete_env(:my_app, :h)' "$t";fi
 case "$k" in
  missing|hidden|direct_missing) sed -i 's/:h, MyApp.First)/:h, Missing.Fallback)/' "$t";;
  drop)sed -i '3s/MyApp.Second/Missing.Dead/' "$cfg";;
  dead)sed -i '11a\    Application.put_env(:my_app, :h, Missing.After)' "$t";;
  alternate)sed -i '10s/    Application/    if System.get_env("OTHER"), do: :ok, else: Application/' "$t";;
  undefined)sed -i '10s/    Application/    if System.get_env("OTHER"), do: :ok, else: Application/' "$t";sed -i '3s/MyApp.Second/Missing.Live/' "$cfg";;
  explicit)sed -i '11s/:h, MyApp.First)/:h, :"Elixir.MyApp.First")/' "$t";;
  dynamic)sed -i '11s/:h, MyApp.First)/:h, String.to_atom(System.get_env("HANDLER", "Elixir.MyApp.First")))/' "$t";;
  skipped)sed -i '11s/:h, MyApp.First)/:h, Missing.Fallback)/;16d' "$t";;
  first)sed -i '11i\    Application.put_env(:my_app, :h, MyApp.Second)' "$t";sed -i '3s/MyApp.Second/Missing.Dead/' "$cfg";;
  same)sed -i '3s/MyApp.Second/MyApp.First/' "$cfg";;
  before)sed -i '10i\    IO.inspect(apply(Application.fetch_env!(:my_app, :h), :run, [:old]))' "$t";;
 esac
 if [[ $k = direct* ]];then sed -i '11s/p = if .*do: /mod = /;11s/), else:.*/)/;12,18c\    IO.inspect(apply(mod, :run, [:atom]))' "$t";fi;;
 boot)echo 'import Config
config :my_app, :h, MyApp.First' >"$k/config/runtime.exs";sed -i '10a\    Application.put_env(:my_app, :h, Missing.After)' "$t";;
 after)sed -i '10a\    Application.put_env(:my_app, :h, Missing.After)' "$t";;
 live)sed -i '10i\    Application.put_env(:my_app, :h, Missing.Live)
 10a\    Application.put_env(:my_app, :h, MyApp.Second)' "$t";;
 early)sed -i '10a\    Application.put_env(:my_app, :h, MyApp.Second)' "$t";sed -i '3s/MyApp.Second/Missing.Live/' "$cfg";;
 conditional)sed -i '10i\    if System.get_env("OTHER"), do: Application.put_env(:my_app, :h, MyApp.First), else: :ok
 10a\    Application.put_env(:my_app, :h, Missing.After)' "$t";;
 bind|readback)
 sed -i '10i\    mod = Application.fetch_env!(:my_app, :h)\n    Application.put_env(:my_app, :h, Missing.After)
 10s/Application.fetch_env!(:my_app, :h)/mod/' "$t"
 if [[ $k = readback ]];then sed -i '12i\    Application.put_env(:my_app, :h, mod)' "$t";fi;;
 helper)
 sed -i '9i\  def read(), do: Application.fetch_env!(:my_app, :h)
 10s/Application.fetch_env!(:my_app, :h)/read()/' "$t"
 sed -i '11a\    Application.put_env(:my_app, :h, Missing.After)' "$t"
 ;;
 *) exit 1;;
 esac
done
for mode in native actor;do
 for k in "${cases[@]}";do
   pkg="$k-$mode-out"
   exn emit-rust "$k" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
   choices=(base next)
   case "$k" in
     after) roles='[["config.exs",3,21,"Elixir.MyApp.Second"],["main.ex",10,100,"Elixir.MyApp.First"]]' ;;
     conditional) choices+=(other);roles='[["config.exs",3,21,"Elixir.MyApp.Second"],["main.ex",10,70,"Elixir.MyApp.First"],["main.ex",11,100,"Elixir.MyApp.First"]]' ;;
     bind) roles='[["config.exs",3,21,"Elixir.MyApp.Second"],["main.ex",12,68,"Elixir.MyApp.First"]]' ;;
     readback) roles='[["config.exs",3,21,"Elixir.MyApp.Second"],["main.ex",13,68,"Elixir.MyApp.First"]]' ;;
     helper) roles='[["config.exs",3,21,"Elixir.MyApp.Second"],["main.ex",11,71,"Elixir.MyApp.First"]]' ;;
     boot) roles='[["main.ex",10,100,"Elixir.MyApp.First"],["runtime.exs",2,21,"Elixir.MyApp.First"]]' ;;
     drop|dead|same) roles='[["main.ex",11,73,"Elixir.MyApp.First"],["main.ex",11,110,"Elixir.MyApp.First"]]' ;;
     hidden) roles='[["config.exs",3,21,"Elixir.MyApp.Second"],["main.ex",10,115,"Elixir.MyApp.First"]]' ;;
     alternate) choices+=(other);roles='[["config.exs",3,21,"Elixir.MyApp.Second"],["main.ex",11,73,"Elixir.MyApp.First"],["main.ex",11,110,"Elixir.MyApp.First"]]' ;;
     explicit) roles='[["main.ex",11,120,"Elixir.MyApp.First"]]' ;;
     skipped) roles='[["main.ex",11,115,"Elixir.MyApp.First"]]' ;;
     first) roles='[["main.ex",11,38,"Elixir.MyApp.Second"],["main.ex",12,110,"Elixir.MyApp.First"]]' ;;
     before) roles='[["config.exs",3,21,"Elixir.MyApp.Second"],["main.ex",12,73,"Elixir.MyApp.First"],["main.ex",12,110,"Elixir.MyApp.First"]]' ;;
     direct) choices=(base);roles='[["main.ex",11,44,"Elixir.MyApp.First"]]' ;;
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
     if [[ $choice = other ]];then flag=(NEXT=1 OTHER=1);fi
     {
       if [[ $k = before ]];then echo '{:ok, {:second, :old}}';fi
       case "$k:$choice" in
         direct:base) echo '{:ok, {:first, :atom}}' ;;
         *:base) echo '{:ok, {:first, :copied}}' ;;
         skipped:next) echo ':noise' ;;
         after:next|conditional:next|bind:next|readback:next|helper:next|hidden:next|alternate:other|first:next) echo '{:ok, {:second, :atom}}' ;;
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
     echo "accepted an invalid scalar callback in $k for $mode" >&2
     exit 1
   fi
   case "$k" in
     missing|direct_missing) sed 's/MyApp.Handler/Missing.Fallback/g;s/:handler)/:h)/' expected-config-error ;;
     dynamic) sed 's|config/runtime.exs|An application write|;s/:directory)/:h)/' expected-unbounded-directory ;;
     *) sed 's/MyApp.Handler/Missing.Live/g;s/:handler)/:h)/' expected-config-error ;;
   esac >expected
   tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
   diff -u expected actual
 done
done
)
