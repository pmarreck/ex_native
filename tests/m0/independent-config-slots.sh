# A module name shared by two tuple fields has two source locations.
# Only the branch and field supplying apply/3 own receiver roles.
(
mkdir config-slots
cp expected-config-error expected-unbounded-directory config-slots/
cd config-slots
base=../config-numeric/numeric_before
cases=(slot elem wrapped guard tag nested_map raw helper first label literal assigned isolated)
bad=(missing dynamic deep literal_bad)
for k in "${cases[@]}" "${bad[@]}";do
 mkdir "$k";cp -r "$base/"{config,lib,mix.exs} "$k/"
 t=$k/lib/main.ex
 sed -i '15s/, k1, 2)/, k1, {MyApp.Second, MyApp.Second})/;17s/{:ok, v}/{:ok, {_, v}}/' "$t"
 case "$k" in
    slot) ;;
   first)sed -i '17s/{_, v}/{v, _}/' "$t";;
   label)sed -i '15s/{MyApp.Second, MyApp.Second}/{{:a, :b}, MyApp.Second}/' "$t";;
   literal|literal_bad)
     sed -i '15s/Map.put(%{k1 => m, k2 => Missing.Data}, k1, {MyApp.Second, MyApp.Second})/%{k1 => m, k2 => Missing.Data, k1 => {MyApp.Second, MyApp.Second}}/' "$t"
     if [[ $k = literal_bad ]];then sed -i '15s/{MyApp.Second, MyApp.Second}/{MyApp.Second, Missing.Real}/' "$t";fi;;
   assigned)sed -i '15s/{MyApp.Second, MyApp.Second}/pair/;15i\    pair = {MyApp.Second, MyApp.Second}' "$t";;
   isolated)sed -i '15s/{MyApp.Second, MyApp.Second}/{:"elem(1)", MyApp.Second}/' "$t";;
    missing)sed -i '15s/{MyApp.Second, MyApp.Second}/{Missing.Tag, Missing.Real}/' "$t";;
    dynamic)sed -i '15s/{MyApp.Second, MyApp.Second}/{Missing.Tag, String.to_atom(System.get_env("MOD"))}/' "$t";;
    elem)sed -i '16,19c\    mod = elem(Map.fetch!(Application.fetch_env!(:my_app, :map), k1), 1)' "$t";;
    wrapped)sed -i '15s/{MyApp.Second, MyApp.Second}/{Missing.Tag, {MyApp.Second, Missing.Data}}/;17s/{_, v}/{_, {v, _}}/' "$t";;
    deep)sed -i '15s/{MyApp.Second, MyApp.Second}/{Missing.Tag, {Missing.Real, Missing.Data}}/;17s/{_, v}/{_, {v, _}}/' "$t";;
    guard)sed -i '17s/{_, v}/v/;15s/{MyApp.Second, MyApp.Second}/{Missing.Tag, Missing.Real}/' "$t";;
    tag)sed -i '17s/{_, v}/{v, _}/;15s/{MyApp.Second, MyApp.Second}/{MyApp.Second, Missing.Real}/' "$t";;
    nested_map)sed -i '15s/{MyApp.Second, MyApp.Second}/{Missing.Tag, %{label: Missing.Data, mod: MyApp.Second}}/;17s/{_, v}/{_, %{mod: v}}/' "$t";;
    raw)sed -i '16s/Map.fetch(\(.*\), k1)/:maps.find(k1, \1)/' "$t";;
    helper)sed -i '9i\  def select({_, v}), do: v' "$t";sed -i '17,20c\    mod = select(Map.fetch!(Application.fetch_env!(:my_app, :map), k1))' "$t";;
 esac
done
for mode in native actor;do
 for k in "${cases[@]}";do
   pkg="$k-$mode-out"
   exn emit-rust "$k" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
   case "$k" in
     slot|elem|wrapped|raw)roles='[["main.ex",15,99,"Elixir.MyApp.Second"]]' ;;
     helper)roles='[["main.ex",16,99,"Elixir.MyApp.Second"]]' ;;
     nested_map)roles='[["main.ex",15,126,"Elixir.MyApp.Second"]]' ;;
     label)roles='[["main.ex",15,95,"Elixir.MyApp.Second"]]' ;;
     literal)roles='[["main.ex",15,92,"Elixir.MyApp.Second"]]' ;;
     assigned)roles='[["main.ex",15,27,"Elixir.MyApp.Second"]]' ;;
     isolated)roles='[["main.ex",15,97,"Elixir.MyApp.Second"]]' ;;
     first|tag)roles='[["main.ex",15,85,"Elixir.MyApp.Second"]]' ;;
     guard)roles='[["main.ex",18,12,"Elixir.MyApp.First"]]' ;;
     *)exit 1;;
   esac
   jq -e --argjson roles "$roles" '
     [.[] | select(.config_receiver or .receiver_argument) |
      [(.file|split("/")[-1]),.line,.column,.atom]] | sort == $roles
   ' "$pkg/source-aliases.json"
   build_independent_program "$pkg"
   case "$k" in
     guard)echo '{:ok, {:first, :atom}}' ;;
     *)echo '{:ok, {:second, :atom}}' ;;
   esac >expected
   for b in init other;do
     for workers in 1 2 4;do
       env -i PATH=/unavailable A=init B="$b" EXN_WORKER_THREADS="$workers" "$pkg/target/debug/exnative-application" >actual 2>stderr
       test ! -s stderr
       diff -u expected actual
     done
   done
 done
 for k in "${bad[@]}";do
   if exn check "$k" "--$mode" --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr;then
     echo "accepted an invalid configured callback in $k for $mode" >&2
     exit 1
   fi
   path=':map, key path [<computed>, elem(1)]'
   case "$k" in
     missing|deep|literal_bad)
       if [[ $k = deep ]];then path=':map, key path [<computed>, elem(1), elem(0)]';fi
       sed "s/MyApp.Handler/Missing.Real/g;s/:handler)/$path)/" expected-config-error >expected;;
     dynamic)
       sed "s|config/runtime.exs|An application write|;s/:directory)/$path)/" expected-unbounded-directory >expected;;
     *)exit 1;;
   esac
   tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
   diff -u expected actual
 done
done
)
