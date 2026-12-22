# A later binding replaces its key even when some choices are
# containers or numbers. A guard can still choose the local fallback.
(
mkdir config-branches
cp expected-config-error expected-unbounded-directory config-branches/
cd config-branches
base=../config-numeric/numeric_before
cases=(mixed tuple list map case_arms union_arms reverse list_branch map_branch bin_branch fallback shared helper raw)
bad=(dynamic wrong nested inner)
for k in "${cases[@]}" "${bad[@]}";do
 mkdir "$k";cp -r "$base/"{config,lib,mix.exs} "$k/"
 t=$k/lib/main.ex
 value='if(System.get_env("X") == "m", do: MyApp.Second, else: 2)'
 case "$k" in
   tuple)value='{:x, MyApp.Second}';;
   list)value='[1, 2]';;
   map)value='%{x: MyApp.Second}';;
   nested)value='{:x, Missing.Real}';;
   inner)value='%{x: Missing.Real}';;
   reverse)value='if(System.get_env("X") == "m", do: 2, else: MyApp.Second)';;
   dynamic)value='if(System.get_env("X") == "m", do: String.to_atom(System.get_env("MOD")), else: 2)';;
   wrong)value='if(System.get_env("X") == "m", do: Missing.Real, else: 2)';;
   union_arms)value='if(System.get_env("X") == "m", do: MyApp.Second, else: {:x, :y})';;
   list_branch)value='if(System.get_env("X") == "m", do: MyApp.Second, else: [Missing.Real])';;
   map_branch)value='if(System.get_env("X") == "m", do: MyApp.Second, else: %{x: Missing.Real})';;
   bin_branch)value='if(System.get_env("X") == "m", do: MyApp.Second, else: "unused")';;
   raw)value='if(System.get_env("X") == "m", do: :"Elixir.MyApp.Second", else: 2)';;
 esac
 sed -i "s/, k1, 2)/, k1, $value)/" "$t"
 case "$k" in
   shared)sed -i '15s/Missing.Data/MyApp.Second/' "$t";;
   case_arms)sed -i '15c\    value = case System.get_env("X") do\n      "m" -> MyApp.Second\n      _ -> 2\n    end\n    Application.put_env(:my_app, :map, Map.put(%{k1 => m, k2 => Missing.Data}, k1, value))' "$t";;
   fallback)sed -i '18s/MyApp.First/Missing.Real/
   20c\    try do\n      IO.inspect(apply(mod, :run, [:atom]))\n    rescue\n      e in UndefinedFunctionError -> IO.inspect({e.module, e.function, e.arity})\n    end' "$t";;
   helper)sed -i '9i\  def choose("m"), do: MyApp.Second\n  def choose(_), do: 2
     15s/if(System.get_env("X").*2)/choose(System.get_env("X"))/' "$t";;
   nested)sed -i '17s/{:ok, v}/{:ok, {:x, v}}/' "$t";;
   inner)sed -i '17s/{:ok, v}/{:ok, %{x: v}}/' "$t";;
 esac
done
for mode in native actor;do
 for k in "${cases[@]}";do
   pkg="$k-$mode-out"
   exn emit-rust "$k" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
   case "$k" in
     tuple|list|map|raw)roles='[[18,12,"Elixir.MyApp.First"]]' ;;
     case_arms)roles='[[16,14,"Elixir.MyApp.Second"],[22,12,"Elixir.MyApp.First"]]' ;;
     reverse)roles='[[15,128,"Elixir.MyApp.Second"],[18,12,"Elixir.MyApp.First"]]' ;;
     helper)roles='[[9,24,"Elixir.MyApp.Second"],[20,12,"Elixir.MyApp.First"]]' ;;
     fallback)roles='[[15,119,"Elixir.MyApp.Second"],[18,12,"Elixir.Missing.Real"]]' ;;
     mixed|union_arms|list_branch|map_branch|bin_branch|shared)
       roles='[[15,119,"Elixir.MyApp.Second"],[18,12,"Elixir.MyApp.First"]]' ;;
     *)exit 1;;
   esac
   jq -e --argjson roles "$roles" '
     [.[] | select(.config_receiver or .receiver_argument)] as $sites |
     all($sites[]; (.file | endswith("/main.ex")) and .receiver_argument and (.config_receiver | not)) and
     ([$sites[] | [.line,.column,.atom]] | sort) == $roles
   ' "$pkg/source-aliases.json"
   build_independent_program "$pkg"
   for b in init other;do
    for x in m num;do
     case "$k.$x" in
       mixed.m|union_arms.m|case_arms.m|reverse.num|list_branch.m|map_branch.m|bin_branch.m|shared.m|helper.m|raw.m|fallback.m)echo '{:ok, {:second, :atom}}' ;;
       fallback.num)echo '{Missing.Real, :run, 1}' ;;
       *)echo '{:ok, {:first, :atom}}' ;;
     esac >expected
     for workers in 1 2 4;do
       env -i PATH=/unavailable A=init B="$b" X="$x" EXN_WORKER_THREADS="$workers" "$pkg/target/debug/exnative-application" >actual 2>stderr
       test ! -s stderr
       diff -u expected actual
     done
    done
   done
 done
 for k in "${bad[@]}";do
   if exn check "$k" "--$mode" --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr;then
     echo "accepted an invalid configured callback in $k for $mode" >&2
     exit 1
   fi
   path=':map, key path [<computed>]'
   case "$k" in
     wrong|nested|inner)
       if [[ $k = nested ]];then path=':map, key path [<computed>, elem(1)]';fi
       if [[ $k = inner ]];then path=':map, key path [<computed>, :x]';fi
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

# Expansion can reverse the clauses. Use only returned expressions,
# keeping a configured getter distinct from a literal with the same atom.
(
mkdir config-results
cp expected-config-error config-results/
cd config-results
base=../config-numeric/numeric_before
cases=(same_raw block nested_if other_branch same_alias cell other_cell)
bad=(none nil_other bad_cell bad_alt)
for k in "${cases[@]}" "${bad[@]}";do
 mkdir "$k";cp -r "$base/"{config,lib,mix.exs} "$k/"
 t=$k/lib/main.ex
 case "$k" in
 none) value='if(System.get_env("X") == "m", do: MyApp.Second, else: :none)';;
 nil_other) value='if(System.get_env("X") == "m", do: MyApp.Second, else: nil)';;
 same_raw) value='if(System.get_env("X") == "m", do: MyApp.Second, else: :"Elixir.MyApp.Second")';;
 block) value='if(System.get_env("X") == "m", do: (IO.puts("x"); MyApp.Second), else: 2)';;
 nested_if) value='if(System.get_env("X") == "m", do: if(System.get_env("B") == "init", do: MyApp.Second, else: 1), else: 2)';;
 other_branch) value='if(System.get_env("X") == "m", do: MyApp.Second, else: if(System.get_env("B") == "init", do: MyApp.First, else: 2))';;
 same_alias) value='if(System.get_env("X") == "m", do: MyApp.Second, else: MyApp.Second)';;
 cell|other_cell|bad_cell|bad_alt) value='if(System.get_env("X") == "m", do: MyApp.Second, else: if(System.get_env("B") == "init", do: Application.fetch_env!(:my_app, :src), else: 2))'
 case "$k" in
    cell)sed -i '2s/MyApp.First/MyApp.Second/' "$k/config/config.exs";;
    bad_cell)sed -i '2s/MyApp.First/Missing.Real/' "$k/config/config.exs";;
    bad_alt)value=${value/MyApp.Second/Missing.Real};;
   esac;;
 esac
 sed -i "s/, k1, 2)/, k1, $value)/" "$t"
done
for mode in native actor;do
 for k in "${cases[@]}";do
   pkg="$k-$mode-out"
   exn emit-rust "$k" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
   config='[]'
   case "$k" in
     same_raw)roles='[[15,119,"Elixir.MyApp.Second"]]' ;;
     block)roles='[[15,134,"Elixir.MyApp.Second"],[18,12,"Elixir.MyApp.First"]]' ;;
     nested_if)roles='[[15,157,"Elixir.MyApp.Second"],[18,12,"Elixir.MyApp.First"]]' ;;
     other_branch)roles='[[15,119,"Elixir.MyApp.Second"],[15,177,"Elixir.MyApp.First"],[18,12,"Elixir.MyApp.First"]]' ;;
     same_alias)roles='[[15,119,"Elixir.MyApp.Second"],[15,139,"Elixir.MyApp.Second"]]' ;;
     cell|other_cell)
       roles='[[15,119,"Elixir.MyApp.Second"],[18,12,"Elixir.MyApp.First"]]'
       if [[ $k = cell ]];then config='[[2,23,"Elixir.MyApp.Second"]]';else config='[[2,23,"Elixir.MyApp.First"]]';fi;;
     *)exit 1;;
   esac
   jq -e --argjson roles "$roles" --argjson config "$config" '
     [.[] | select(.config_receiver)] as $settings |
     [.[] | select(.receiver_argument)] as $calls |
     all($settings[]; (.file|endswith("/config.exs")) and .config_path == ["my_app","src"]) and
     all($calls[]; .file|endswith("/main.ex")) and
     ([$settings[] | [.line,.column,.atom]] | sort) == $config and
     ([$calls[] | [.line,.column,.atom]] | sort) == $roles
   ' "$pkg/source-aliases.json"
   build_independent_program "$pkg"
   for b in init other;do
    for x in m num;do
     case "$k.$b.$x" in
       block.*.m)printf 'x\n{:ok, {:second, :atom}}\n' ;;
       nested_if.other.m)echo '{:ok, {:first, :atom}}' ;;
       *.m|same_alias.*|same_raw.*|cell.init.num)echo '{:ok, {:second, :atom}}' ;;
       *)echo '{:ok, {:first, :atom}}' ;;
     esac >expected
     for workers in 1 2 4;do
       env -i PATH=/unavailable A=init B="$b" X="$x" EXN_WORKER_THREADS="$workers" "$pkg/target/debug/exnative-application" >actual 2>stderr
       test ! -s stderr
       diff -u expected actual
     done
    done
   done
 done
 for k in "${bad[@]}";do
   if exn check "$k" "--$mode" --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr;then
     echo "accepted a missing callback in $k for $mode" >&2
     exit 1
   fi
   path=':map, key path [<computed>]';name=Missing.Real
   case "$k" in
     none)name=:none ;;
     nil_other)name=:nil ;;
     bad_cell)path=:src ;;
     bad_alt) ;;
     *)exit 1;;
   esac
   sed "s/MyApp.Handler/$name/g;s/:handler)/$path)/" expected-config-error >expected
   tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
   diff -u expected actual
 done
done
)
