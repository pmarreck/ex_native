# A computed key in a list of maps can supply a module even without
# a startup row. Check local, renamed, and inlined calls against the
# original key and value positions, including a second copy as data.
(
mkdir config-remote
cp expected-config-error expected-unbounded-directory config-remote/
cd config-remote
prior=../config-backup/field
cases=(direct renamed builtin inline shadow atom outer inner both list local first saved dynamic startup replaced may rawkey omitted local_default)
bad=(direct_bad renamed_bad builtin_bad inline_bad outer_bad inner_bad both_bad list_bad local_bad first_bad saved_bad dynamic_bad startup_bad may_bad rawkey_bad)
for k in "${cases[@]}" "${bad[@]}";do
 mkdir "$k";cp -r "$prior/"{config,lib,mix.exs} "$k/"
 t=$k/lib/main.ex;cfg=$k/config/config.exs
 sed -i '2,$d' "$cfg"
 case "$k" in
 direct*|renamed*|builtin*|inline*|shadow|atom)
 sed -i '10,11c\    Application.put_env(:my_app, :map, [%{MyApp.key() => MyApp.First, data: MyApp.First}])\n    [%{pick: mod}] = Application.fetch_env!(:my_app, :map)' "$t"
 case "$k" in
  direct*|renamed*)sed -i '8i\  def key(), do: :pick' "$t"
   if [[ $k = renamed* ]];then sed -i '9i\  alias MyApp, as: Keys
   11s/MyApp.key()/Keys.key()/' "$t";fi;;
  builtin*|inline*|shadow*)sed -i '10s/MyApp.key()/String.to_atom(System.get_env("KEY", "pick"))/' "$t"
   if [[ $k = inline* ]];then sed -i '8i\  alias String, as: Text
   10s/String.to_atom/Text.to_atom/' "$t";fi
   if [[ $k = shadow* ]];then sed -i '10s/ => MyApp.First,/ => Missing.Noise, pick: MyApp.Second,/' "$t";fi;;
  atom)sed -i '10s/MyApp.key() => MyApp.First/MyApp.key() => :"Elixir.MyApp.First"/;8i\  def key(), do: :pick' "$t";;
  *)exit 1;;
 esac
 if [[ $k = *_bad ]];then sed -i '/put_env/s/=> MyApp.First/=> Missing.Live/' "$t";fi;;
 outer*|inner*|both*|list*)
 sed -i '8i\  def key(), do: :pick
 10,11c\    Application.put_env(:my_app, :map, [%{MyApp.key() => %{run: MyApp.First, label: Missing.Noise}}])\n    [%{pick: %{run: mod}}] = Application.fetch_env!(:my_app, :map)' "$t"
 case "$k" in
  inner*)sed -i '11s/MyApp.key() => %{run:/row: %{MyApp.key() =>/;12s/pick: %{run:/row: %{pick:/' "$t";;
  outer*);;
  both*)sed -i '11s/%{run:/%{MyApp.key() =>/;12s/%{run:/%{pick:/' "$t";;
  list*)sed -i '11s/%{run: MyApp.First, label: Missing.Noise}/MyApp.First/;12s/%{run: mod}/mod/;11s/\[%/[%{MyApp.key() => Missing.Noise}, %/;12s/\[%/[_, %/' "$t";;
 esac
 if [[ $k = *_bad ]];then sed -i '/put_env/s/MyApp.First/Missing.Live/' "$t";fi;;
 local|local_bad|first*|saved*|dynamic*)
 sed -i '8i\  def key(), do: :pick
 10,11c\    Application.put_env(:my_app, :map, [%{MyApp.key() => MyApp.First, data: MyApp.First}])\n    [%{pick: mod}] = Application.fetch_env!(:my_app, :map)' "$t"
 case "$k" in
  local|local_bad)sed -i '11s/MyApp.key()/key()/' "$t";;
  first*)sed -i '12c\    mod = Map.fetch!(List.first(Application.fetch_env!(:my_app, :map)), :pick)' "$t";;
  saved*)sed -i '12c\    opts = Application.fetch_env!(:my_app, :map)\n    [%{pick: mod} | _] = opts' "$t";;
  dynamic*)sed -i '11i\    k = String.to_atom(System.get_env("FIELD", "pick"))
  11s/MyApp.key()/k/' "$t";;
 esac
 if [[ $k = *_bad ]];then sed -i '/put_env/s/MyApp.First/Missing.Live/' "$t";fi;;
 startup*|replaced|may*|rawkey*|omitted|local_default)
 echo 'config :my_app, :map, %{pick: Missing.Old, data: MyApp.First}' >>"$cfg"
 sed -i '8i\  def key(), do: :pick
 10,11c\    Application.put_env(:my_app, :map, %{MyApp.key() => MyApp.First, data: MyApp.First})\n    mod = Map.fetch!(Application.fetch_env!(:my_app, :map), :pick)' "$t"
 case "$k" in
 may*)sed -i '11s/    Application/    if System.get_env("NEXT"), do: Application/;11s/$/, else: :ok/' "$t"
   if [[ $k = may ]];then sed -i '2s/Missing.Old/MyApp.Second/' "$cfg";fi;;
 rawkey*|omitted|local_default)sed -i '11s/MyApp.key()/String.to_atom(System.get_env("KEY", "pick"))/' "$t"
   if [[ $k = rawkey_bad ]];then sed -i '11s/MyApp.First/Missing.Live/' "$t";fi
   if [[ $k = omitted || $k = local_default ]];then sed -i '12s/Map.fetch!/Map.get/;12s/:pick)/:pick, MyApp.Second)/' "$t"
    if [[ $k = local_default ]];then
      # Map.get's own default is a local module choice. An unknown
      # local receiver raises at runtime, even if its map came from config.
      sed -i '12s/MyApp.Second/Missing.Default/
      13c\    try do\n      IO.inspect(apply(mod, :run, [:atom]))\n    rescue\n      e in UndefinedFunctionError -> IO.inspect({e.module, e.function, e.arity})\n    end' "$t"
    fi
   fi;;
 startup_bad)sed -i '11s/MyApp.First/Missing.Live/' "$t";;
 replaced)sed -i '11s/=> MyApp.First/=> Missing.Noise, pick: MyApp.Second/' "$t";;
 esac;;
 *)exit 1;;
 esac
done
for mode in native actor;do
 for k in "${cases[@]}";do
   pkg="$k-$mode-out"
   exn emit-rust "$k" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
   choices=(base)
   case "$k" in
     direct|first|saved) roles='[["main.ex",11,58,"Elixir.MyApp.First"]]' ;;
     renamed) roles='[["main.ex",12,57,"Elixir.MyApp.First"]]' ;;
     builtin) roles='[["main.ex",10,92,"Elixir.MyApp.First"]]' ;;
     inline) roles='[["main.ex",11,90,"Elixir.MyApp.First"]]' ;;
     shadow) roles='[["main.ex",10,113,"Elixir.MyApp.Second"]]' ;;
     atom) roles='[]' ;;
     outer|inner) roles='[["main.ex",11,65,"Elixir.MyApp.First"]]' ;;
     both) roles='[["main.ex",11,75,"Elixir.MyApp.First"]]' ;;
     list) roles='[["main.ex",11,91,"Elixir.MyApp.First"]]' ;;
     local) roles='[["main.ex",11,52,"Elixir.MyApp.First"]]' ;;
     dynamic) roles='[["main.ex",12,48,"Elixir.MyApp.First"]]' ;;
     startup) roles='[["main.ex",11,57,"Elixir.MyApp.First"]]' ;;
     replaced) roles='[["main.ex",11,78,"Elixir.MyApp.Second"]]' ;;
     may) choices+=(next);roles='[["config.exs",2,31,"Elixir.MyApp.Second"],["main.ex",11,88,"Elixir.MyApp.First"]]' ;;
     rawkey) roles='[["main.ex",11,91,"Elixir.MyApp.First"]]' ;;
     omitted) choices+=(other);roles='[["main.ex",11,91,"Elixir.MyApp.First"],["main.ex",12,65,"Elixir.MyApp.Second"]]' ;;
     local_default) choices+=(other);roles='[["main.ex",11,91,"Elixir.MyApp.First"],["main.ex",12,65,"Elixir.Missing.Default"]]' ;;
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
     if [[ $choice = other ]];then flag=(KEY=other);fi
     {
       case "$k:$choice" in
         local_default:other) echo '{Missing.Default, :run, 1}' ;;
         shadow:*|replaced:*|may:base|omitted:other) echo '{:ok, {:second, :atom}}' ;;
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
     outer_bad) path=':pick, :run' ;;
     inner_bad) path=':row, :pick' ;;
     both_bad) path=':pick, :pick' ;;
     *) path=':pick' ;;
   esac
   case "$k" in
     may_bad) name=Missing.Old ;;
     *) name=Missing.Live ;;
   esac
   sed "s/MyApp.Handler/$name/g;s/:handler)/:map, key path [$path])/" expected-config-error >expected
   tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
   diff -u expected actual
 done
done
)
