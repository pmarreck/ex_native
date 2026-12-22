# Select a module from an immutable list before writing it into a
# setting. A default runs even when the selected item wins.
(
mkdir config-endpoints
cp expected-config-error expected-unbounded-directory config-endpoints/
cd config-endpoints
mkdir -p saved_list/{config,lib}
cp ../configured-handler/mix.exs saved_list/
cat >saved_list/config/config.exs <<'EX'
import Config
config :my_app, :src, MyApp.First
EX
cat >saved_list/lib/main.ex <<'EX'
defmodule MyApp.First do
  def run(label), do: {:ok, {:first, label}}
end
defmodule MyApp.Second do
  def run(label), do: {:ok, {:second, label}}
end
defmodule MyApp do
  def key(), do: :pick
  def wrap(k, m), do: [{k, m}]
  def copied do
    list = [MyApp.Second, {:x, MyApp.First}]
    Application.put_env(:my_app, :callback, List.first(list))
    mod = Application.fetch_env!(:my_app, :callback)
    IO.inspect(apply(mod, :run, [:atom]))
  end
end
EX
project(){
 local k=$1 expr=$2 list=$3
 cp -r saved_list "$k"
 sed -i "s/list = .*/list = $list/;s/List.first(list)/$expr/" "$k/lib/main.ex"
}
project saved_list_bad 'List.first(list)' '[Missing.Real, {:x, MyApp.First}]'
project head 'hd(list)' '[MyApp.Second, {:x, MyApp.First}]'
project two 'List.first(list)' '[MyApp.Second, MyApp.First]'
project same 'List.first(list)' '[MyApp.Second, MyApp.Second]'
project num 'List.first(list)' '[MyApp.Second, 12]'
project last 'List.last(list)' '[{:x, MyApp.First},MyApp.Second]'
project label 'List.first(list)' '[MyApp.Second, {:x, Missing.Label}]'
project default 'List.first(list, Missing.Default)' '[MyApp.Second, {:x, MyApp.First}]'
project tail 'hd(tl(list))' '[{:x, MyApp.First}, MyApp.Second]'
project chosen 'List.first(list)' '[MyApp.Second, Missing.Label]'
project nested 'List.first(list)' '[MyApp.Second, [MyApp.First]]'
project param 'List.first(list)' '[Application.fetch_env!(:my_app, :src), {:x, Missing.Label}]'
project extra 'List.first(list)' '[MyApp.Second, {:x, MyApp.First}, 12]'
project eager 'List.first(list, fallback())' '[MyApp.Second, Missing.Label]'
sed -i '/^  def wrap(/c\  def fallback do\n    IO.puts("fallback evaluated")\n    Missing.Default\n  end' eager/lib/main.ex
project unbounded 'List.last(list, MyApp.Second)' '[MyApp.Second, String.to_atom(System.get_env("MOD"))]'
project empty 'List.last(list, MyApp.Second)' '[]'
project empty_bad 'List.first(list, Missing.Real)' '[]'
project bad_last 'List.last(list)' '[MyApp.First, Missing.Real]'
project alias 'List.last(list)' '[MyApp.Second, MyApp.Second]'
project raw 'List.first(list)' '[:"Elixir.MyApp.Second", MyApp.First]'
project bang 'List.first!(list)' '[MyApp.Second, Missing.Label]'
project second 'List.first(list)' '[MyApp.Second, Missing.Label]'
sed -i '/^    Application.put_env(/c\    saved = List.first(list)\n    Application.put_env(:my_app, :callback, saved)' second/lib/main.ex
project branch 'List.first(list)' '[if(System.get_env("X") == "m", do: MyApp.Second, else: MyApp.First), Missing.Label]'
project maybe 'List.first(list, Missing.Real)' 'if(System.get_env("X") == "m", do: [MyApp.Second], else: [])'
project unknown 'List.first(list)' 'if(System.get_env("X") == "m", do: [MyApp.Second], else: [Missing.Real])'
project forwarded 'List.first(list, Missing.Real)' '[MyApp.Second, Missing.Label]'
sed -i '/^  def wrap(/c\  def pick(list), do: List.first(list, Missing.Real)
/^    Application.put_env(/s/List.first(list, Missing.Real)/pick(list)/' forwarded/lib/main.ex
project dynamic 'List.first(list, String.to_atom(System.get_env("MOD")))' '[MyApp.Second, Missing.Label]'
# Compare selected positions with the same atom in adjacent fields.
project shadow 'List.first(list)' '[if(System.get_env("X") == "m", do: MyApp.Second, else: MyApp.First), MyApp.Second]'
project data 'List.last(list)' '[if(System.get_env("X") == "m", do: MyApp.Second, else: MyApp.First), MyApp.Second]'
project same_text 'List.first(list)' '[if(System.get_env("X") == "m", do: :"Elixir.MyApp.Second", else: MyApp.First), MyApp.Second]'
project double 'List.last(list)' '[if(System.get_env("X") == "m", do: MyApp.Second, else: MyApp.First), if(System.get_env("X") == "m", do: MyApp.First, else: MyApp.Second)]'
project branch_bad 'List.first(list)' '[if(System.get_env("X") == "m", do: Missing.Real, else: MyApp.First), MyApp.Second]'
project float 'List.first(list)' '[MyApp.Second, 0.5, "MyApp.First", MyApp.First]'
project miss 'List.first(list)' '[MyApp.Second, Missing.Label]'
sed -i '/^  def wrap(/c\  def pick(list), do: List.last(list, MyApp.First)
/^    Application.put_env(/s/List.first(list)/pick(list)/' miss/lib/main.ex
project keep 'List.last(list)' '[MyApp.First, MyApp.Second]'
sed -i '/^  def wrap(/c\  def pick(list), do: List.last(list, Missing.Real)
/^    Application.put_env(/s/List.last(list)/pick(list)/' keep/lib/main.ex
project uncertain 'List.first(list, MyApp.First)' 'if(System.get_env("X") == "m", do: [MyApp.Second], else: [])'
project certain 'List.first(list)' 'if(System.get_env("X") == "m", do: [MyApp.Second], else: [MyApp.First])'
project branch_same 'List.first(list)' '[if(System.get_env("X") == "m", do: MyApp.Second, else: MyApp.Second), Missing.Label]'
project keyword 'Keyword.get(list, :x)' '[MyApp.Second, {:x, MyApp.First}]'
project keyword_bang 'Keyword.fetch!(list, :x)' '[MyApp.Second, {:x, MyApp.First}]'
project via_var 'List.first(list)' '[MyApp.Second, {:x, MyApp.First}]'
sed -i '/^    Application.put_env(/c\    chosen = List.first(list)\n    also = chosen\n    Application.put_env(:my_app, :callback, also)' via_var/lib/main.ex
project negative 'List.first(list)' '[MyApp.Second, -12]'
project negative_float 'List.first(list)' '[MyApp.Second, -1.25]'
project interpolation 'List.first(list)' '[MyApp.Second, "value#{System.get_env(\"X\")}"]'
sed -i 's/\\"/"/g' interpolation/lib/main.ex
project empty_forwarded 'List.first(list)' '[]'
sed -i '/^  def wrap(/c\  def pick(list), do: List.first(list, Missing.Real)
/^    Application.put_env(/s/List.first(list)/pick(list)/' empty_forwarded/lib/main.ex
project case_same 'List.first(list)' '[case System.get_env("X") do "m" -> MyApp.Second; _ -> MyApp.Second end, MyApp.First]'
project ignored_same 'List.last(list)' '[if(System.get_env("X") == "m", do: MyApp.Second, else: MyApp.Second), MyApp.Second]'
project stacked 'List.first(list)' '[if(System.get_env("X") == "m", do: MyApp.Second, else: MyApp.Second), if(System.get_env("X") == "m", do: MyApp.Second, else: MyApp.Second)]'
project repeated 'List.last(list)' 'if(System.get_env("X") == "m", do: [MyApp.Second], else: [MyApp.Second])'
project alt 'List.first(list)' 'if(System.get_env("X") == "m", do: [MyApp.Second, MyApp.First], else: [MyApp.First, MyApp.Second])'
project optional 'List.first(list, Missing.Real)' 'if(System.get_env("X") == "m", do: [MyApp.Second], else: [MyApp.First])'
project atom 'List.first(list)' 'if(System.get_env("X") == "m", do: [:"Elixir.MyApp.Second"], else: [MyApp.Second])'
project absent 'List.last(list)' 'if(System.get_env("X") == "m", do: [MyApp.Second], else: [])'
project many 'List.first(list)' 'if(System.get_env("X") == "m", do: [MyApp.Second, MyApp.Second], else: [MyApp.Second, MyApp.Second])'

# Indexed selection uses the physical list position, including
# repeated names, mixed data, and negative offsets from the end.
project index_zero 'Enum.at(list, 0)' '[MyApp.Second, Missing.Label]'
project index_zero_bad 'Enum.at(list, 0)' '[Missing.Real, MyApp.First]'
project index_final 'Enum.fetch!(list, -1)' '[Missing.Label, MyApp.First]'
project index_fallback 'Enum.at(list, 4, MyApp.First)' '[Missing.Label, MyApp.Second]'
project index_first 'List.first(list)' '[MyApp.Second, Missing.Label]'
project index_middle 'Enum.at(list, 1)' '[Missing.Label, MyApp.Second, Missing.Other]'
project index_penult 'Enum.fetch!(list, -2)' '[Missing.Label, MyApp.Second, Missing.Other]'
project index_same 'Enum.at(list, 1)' '[MyApp.Second, MyApp.Second, MyApp.Second]'
project index_hidden 'Enum.at(list, 1, Missing.Real)' '[MyApp.First, MyApp.Second]'
project index_bad_default 'Enum.at(list, -3, Missing.Real)' '[MyApp.Second, MyApp.First]'
project index_bad_fetch 'Enum.fetch!(list, 1)' '[MyApp.Second, Missing.Real]'
project index_nested 'Enum.at(list, 1)' '[{:a, Missing.Label}, MyApp.Second, 42]'
project index_eager 'Enum.at(list, 1, fallback())' '[MyApp.First, MyApp.Second]'
sed -i '/^  def key()/c\  def fallback do\n    IO.puts("fallback evaluated")\n    MyApp.First\n  end' index_eager/lib/main.ex
project index_uncertain 'Enum.at(list, 1, MyApp.First)' 'if(System.get_env("X") == "m", do: [Missing.Label, MyApp.Second], else: [Missing.Other])'
project index_unbounded 'Enum.at(list, 0)' '[String.to_atom(System.get_env("MOD")), MyApp.Second]'
project index_signed 'Enum.at(list, -3, MyApp.Second)' '[Missing.Real, Missing.Label]'
project index_bound 'Enum.at(list, pos)' '[MyApp.First, MyApp.Second]'
sed -i '/^    list =/i\    pos = 1' index_bound/lib/main.ex
project index_maybe 'Enum.at(list, 1)' '[MyApp.First, if(System.get_env("X") == "m", do: MyApp.Second, else: Missing.Real)]'
project index_forwarded 'choose(list)' '[Missing.Label, MyApp.Second, MyApp.First]'
sed -i '/^  def key()/c\  def choose(values), do: Enum.fetch!(values, 1)' index_forwarded/lib/main.ex
project index_payload 'Enum.at(list, 1)' '[:raw, MyApp.Second, :unused]'
project index_repeat 'Enum.at(list, 1)' '[:"Elixir.MyApp.Second", MyApp.Second, MyApp.Second]'
project index_empty 'Enum.at(list, 0, MyApp.Second)' '[]'

project index_neg_alt 'Enum.at(list, -2, MyApp.First)' 'if(System.get_env("X") == "m", do: [MyApp.Second, Missing.Label], else: [Missing.Other])'
project index_neg_lengths 'Enum.fetch!(list, -2)' 'if(System.get_env("X") == "m", do: [MyApp.Second, Missing.Label], else: [Missing.Other, MyApp.First, Missing.Label])'
project index_dynamic_in 'Enum.at(list, pos, MyApp.First)' '[MyApp.First, MyApp.Second]'
sed -i '/^    list =/i\    pos = if System.get_env("X") == "m", do: 1, else: 0' index_dynamic_in/lib/main.ex
project index_pass 'choose(1, list, MyApp.First)' '[Missing.Label, MyApp.Second, Missing.Other]'
sed -i '/^  def key()/c\  def choose(index, items, other), do: Enum.at(items, index, other)' index_pass/lib/main.ex
project index_with_default 'choose(list)' '[Missing.Label, MyApp.Second, Missing.Other]'
sed -i '/^  def key()/c\  def choose(items), do: Enum.at(items, 1, Missing.Real)' index_with_default/lib/main.ex
project index_setting 'Enum.at(list, 1)' '[Missing.Label, Application.fetch_env!(:my_app, :src)]'
project index_dyn_raw 'Enum.at(list, 0, MyApp.First)' '[MyApp.Second, String.to_atom(System.get_env("MOD"))]'
project index_read 'Enum.at(list, -2, MyApp.First)' '[MyApp.Second, Missing.Other, Missing.Label]'
project index_dynamic 'Enum.at(list, pos, MyApp.First)' '[MyApp.Second, MyApp.First]'
sed -i '/^    list =/i\    pos = byte_size(System.get_env("X")) - 1' index_dynamic/lib/main.ex
project index_dynamic_bad 'Enum.at(list, pos, MyApp.First)' '[Missing.Real, MyApp.Second]'
sed -i '/^    list =/i\    pos = byte_size(System.get_env("X")) - 1' index_dynamic_bad/lib/main.ex
project index_saved 'Enum.at(list, 0)' '[Application.fetch_env!(:my_app, :src), Missing.Label]'
project index_restrict 'Enum.at(list, pos)' '[MyApp.Second, Missing.Real, MyApp.First]'
sed -i '/^    list =/i\    pos = if System.get_env("X") == "m", do: 0, else: 2' index_restrict/lib/main.ex
project index_forward_default 'choose(MyApp.Second, list, -3)' '[Missing.Label, MyApp.First]'
sed -i '/^  def key()/c\  def choose(other, items, idx), do: Enum.at(items, idx, other)' index_forward_default/lib/main.ex
project index_mixed 'Enum.fetch!(list, -1)' '[String.to_atom(System.get_env("MOD")), MyApp.Second]'

# An index can come from a default argument or the same binding as
# the source list. Keep independent flags separate.
project index_default_bad 'choose(list)' '[Missing.Label, MyApp.Second]'
sed -i '/^  def key()/c\  def choose(items), do: Enum.at(items, 9, Missing.Real)' index_default_bad/lib/main.ex
project index_default_good 'choose(list)' '[Missing.Real, MyApp.Second]'
sed -i '/^  def key()/c\  def choose(items), do: Enum.at(items, 9, MyApp.First)' index_default_good/lib/main.ex
project index_arity 'choose(list)' '[Missing.Label, MyApp.Second]'
sed -i '/^  def key()/c\  def choose(items, i \\\\ 1), do: Enum.at(items, i)' index_arity/lib/main.ex
project index_nested_idx 'Enum.at(list, n)' '[MyApp.Second, Missing.Label, MyApp.First]'
sed -i '/^    list =/i\    zero = 0\n    n = if System.get_env("X") == "m", do: zero, else: 2' index_nested_idx/lib/main.ex
project index_correlate 'Enum.at(list, i)' 'if flag, do: [MyApp.Second, Missing.Label], else: [Missing.Real, MyApp.First]'
sed -i '/^    list =/i\    flag = System.get_env("X") == "m"\n    i = if flag, do: 0, else: 1' index_correlate/lib/main.ex
project index_independent 'Enum.at(list, i)' 'if flag, do: [MyApp.Second, Missing.Real], else: [Missing.Real, MyApp.First]'
sed -i '/^    list =/i\    flag = System.get_env("X") == "m"\n    other = System.get_env("X") != "m"\n    i = if other, do: 0, else: 1' index_independent/lib/main.ex
project index_cross 'Enum.at(list, i)' 'if flag, do: [Missing.Real, MyApp.Second], else: [MyApp.First, Missing.Real]'
sed -i '/^    list =/i\    flag = System.get_env("X") == "m"\n    i = if flag, do: 0, else: 1' index_cross/lib/main.ex
project index_explicit 'Enum.at(list, i)' 'case flag do :yes -> [MyApp.Second, Missing.Label]; _ -> [Missing.Real, MyApp.First] end'
sed -i '/^    list =/i\    flag = if System.get_env("X") == "m", do: :yes, else: :no\n    i = case flag do :yes -> 0; _ -> 1 end' index_explicit/lib/main.ex
cases=(saved_list head two same num last label default tail chosen nested param extra eager empty alias raw bang second branch forwarded dynamic
       shadow data same_text double float keep uncertain certain branch_same keyword keyword_bang
       via_var negative negative_float interpolation case_same ignored_same stacked repeated alt optional atom many)
bad=(saved_list_bad unbounded empty_bad bad_last maybe unknown branch_bad miss empty_forwarded absent)
cases+=(index_zero index_final index_fallback index_first index_middle index_penult index_same
        index_hidden index_nested index_eager index_uncertain index_signed index_bound
        index_forwarded index_payload index_repeat index_empty)
bad+=(index_zero_bad index_bad_default index_bad_fetch index_unbounded index_maybe)
cases+=(index_neg_alt index_neg_lengths index_dynamic_in index_pass index_with_default
        index_setting index_dyn_raw index_dynamic index_saved index_restrict
        index_forward_default index_mixed)
bad+=(index_read index_dynamic_bad)
cases+=(index_default_good index_arity index_nested_idx index_correlate index_explicit)
bad+=(index_default_bad index_independent index_cross)
# An empty loop preserves the previous setting. In a nonempty
# loop a read can see a write made at the end of the last iteration.
for k in loop_ok loop_plain loop_list loop_single loop_other loop; do
  cp -R saved_list "$k"
  sed -i '/^    list =/,$d' "$k/lib/main.ex"
  # parser corpus: captured config-endpoints
  cat >>"$k/lib/main.ex" <<'EX'
    list = [MyApp.First, MyApp.Second]
    for x <- list do
      Application.put_env(:my_app, :callback, Enum.at([x, MyApp.Second], 0))
      mod = Application.fetch_env!(:my_app, :callback)
      IO.inspect(apply(mod, :run, [:atom]))
    end
  end
end
EX
  capture_parser_source config-endpoints "$k/lib/main.ex"
done
sed -i '/^    list =/s/MyApp.Second/Missing.Real/' loop/lib/main.ex
sed -i 's/Enum.at(\[x, MyApp.Second\], 0)/x/' loop_plain/lib/main.ex
sed -i 's/Enum.at(\[x, MyApp.Second\], 0)/List.first([x, MyApp.Second])/' loop_list/lib/main.ex
sed -i 's/\[MyApp.First, MyApp.Second\]/[MyApp.First]/' loop_single/lib/main.ex
sed -i 's/MyApp.Second\], 0)/MyApp.Second], 1)/' loop_other/lib/main.ex
for k in carry carry_bad initial_bad skip skip_bad filtered;do
 cp -R saved_list "$k"
 sed -i '/^    list =/,$d' "$k/lib/main.ex"
 # parser corpus: captured config-endpoints
 cat >>"$k/lib/main.ex" <<'EX'
    Application.put_env(:my_app, :callback, MyApp.First)
    list = if System.get_env("X") == "m", do: [MyApp.Second, MyApp.First], else: []
    for x <- list do
      prev = Application.fetch_env!(:my_app, :callback)
      IO.inspect(apply(prev, :run, [:atom]))
      Application.put_env(:my_app, :callback, Enum.at([x, Missing.Label], 0))
    end
    :ok
  end
end
EX
 capture_parser_source config-endpoints "$k/lib/main.ex"
done
for k in skip skip_bad filtered;do
 sed -i '/^      prev =/d;/^      IO.inspect/d;/^    :ok/c\    mod = Application.fetch_env!(:my_app, :callback)\n    IO.inspect(apply(mod, :run, [:atom]))' "$k/lib/main.ex"
done
sed -i 's/^    for x <- list do/    for x <- list, x != MyApp.First do/' filtered/lib/main.ex
sed -i '/^    list =/s/\[MyApp.Second, MyApp.First\]/[MyApp.Second]/' skip/lib/main.ex skip_bad/lib/main.ex
sed -i '/^    Application.put_env/s/MyApp.First/Missing.Real/' initial_bad/lib/main.ex skip_bad/lib/main.ex
sed -i '/^    list =/s/MyApp.Second/Missing.Real/' carry_bad/lib/main.ex
for k in carry filtered carry_bad;do
 cp -R "$k" "rows_$k"
 sed -i 's/for x <- list/for row <- [list], x <- row/' "rows_$k/lib/main.ex"
done
cases+=(loop_ok loop_plain loop_list loop_single loop_other carry skip filtered rows_carry rows_filtered)
bad+=(loop carry_bad initial_bad skip_bad rows_carry_bad)
for mode in native actor;do
 for k in "${cases[@]}";do
   pkg=$k-$mode
   exn emit-rust "$k" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
   config='[]'
   case "$k" in
     saved_list|head|two|same|num|label|default|chosen|nested|extra|bang|second|forwarded|dynamic)
       roles='[[11,13,"Elixir.MyApp.Second"]]' ;;
     last)roles='[[11,31,"Elixir.MyApp.Second"]]' ;;
     tail)roles='[[11,32,"Elixir.MyApp.Second"]]' ;;
     alias)roles='[[11,27,"Elixir.MyApp.Second"]]' ;;
     param)roles='[]';config='[[2,23,"Elixir.MyApp.First"]]' ;;
     raw)roles='[]' ;;
     empty)roles='[[12,61,"Elixir.MyApp.Second"]]' ;;
     eager)roles='[[14,13,"Elixir.MyApp.Second"]]' ;;
     branch)roles='[[11,48,"Elixir.MyApp.Second"],[11,68,"Elixir.MyApp.First"]]' ;;
     shadow)roles='[[11,48,"Elixir.MyApp.Second"],[11,68,"Elixir.MyApp.First"]]' ;;
     data)roles='[[11,82,"Elixir.MyApp.Second"]]' ;;
     same_text)roles='[[11,78,"Elixir.MyApp.First"]]' ;;
     double)roles='[[11,117,"Elixir.MyApp.First"],[11,136,"Elixir.MyApp.Second"]]' ;;
     float|via_var|negative|negative_float|interpolation)roles='[[11,13,"Elixir.MyApp.Second"]]' ;;
     keep)roles='[[11,26,"Elixir.MyApp.Second"]]' ;;
     uncertain)roles='[[11,48,"Elixir.MyApp.Second"],[12,62,"Elixir.MyApp.First"]]' ;;
     certain|optional)roles='[[11,48,"Elixir.MyApp.Second"],[11,70,"Elixir.MyApp.First"]]' ;;
     branch_same|stacked)roles='[[11,48,"Elixir.MyApp.Second"],[11,68,"Elixir.MyApp.Second"]]' ;;
     keyword|keyword_bang)roles='[[11,32,"Elixir.MyApp.First"]]' ;;
     case_same)roles='[[11,48,"Elixir.MyApp.Second"],[11,67,"Elixir.MyApp.Second"]]' ;;
     ignored_same)roles='[[11,83,"Elixir.MyApp.Second"]]' ;;
     repeated)roles='[[11,48,"Elixir.MyApp.Second"],[11,70,"Elixir.MyApp.Second"]]' ;;
     alt)roles='[[11,48,"Elixir.MyApp.Second"],[11,83,"Elixir.MyApp.First"]]' ;;
     atom)roles='[[11,80,"Elixir.MyApp.Second"]]' ;;
     many)roles='[[11,48,"Elixir.MyApp.Second"],[11,84,"Elixir.MyApp.Second"]]' ;;
     index_zero|index_first)roles='[[11,13,"Elixir.MyApp.Second"]]' ;;
     index_final)roles='[[11,28,"Elixir.MyApp.First"]]' ;;
     index_fallback)roles='[[12,62,"Elixir.MyApp.First"]]' ;;
     index_middle|index_penult|index_forwarded)roles='[[11,28,"Elixir.MyApp.Second"]]' ;;
     index_same)roles='[[11,27,"Elixir.MyApp.Second"]]' ;;
     index_hidden)roles='[[11,26,"Elixir.MyApp.Second"]]' ;;
     index_nested)roles='[[11,34,"Elixir.MyApp.Second"]]' ;;
     index_eager)roles='[[14,26,"Elixir.MyApp.Second"]]' ;;
     index_uncertain)roles='[[11,63,"Elixir.MyApp.Second"],[12,62,"Elixir.MyApp.First"]]' ;;
     index_signed)roles='[[12,63,"Elixir.MyApp.Second"]]' ;;
     index_bound)roles='[[12,26,"Elixir.MyApp.Second"]]' ;;
     index_payload)roles='[[11,19,"Elixir.MyApp.Second"]]' ;;
     index_repeat)roles='[[11,37,"Elixir.MyApp.Second"]]' ;;
     index_empty)roles='[[12,62,"Elixir.MyApp.Second"]]' ;;
     index_neg_alt)roles='[[11,48,"Elixir.MyApp.Second"],[12,63,"Elixir.MyApp.First"]]' ;;
     index_neg_lengths)roles='[[11,48,"Elixir.MyApp.Second"],[11,100,"Elixir.MyApp.First"]]' ;;
     index_dynamic_in)roles='[[12,13,"Elixir.MyApp.First"],[12,26,"Elixir.MyApp.Second"]]' ;;
     index_pass|index_with_default)roles='[[11,28,"Elixir.MyApp.Second"]]' ;;
     index_setting|index_saved)roles='[]';config='[[2,23,"Elixir.MyApp.First"]]' ;;
     index_dyn_raw)roles='[[11,13,"Elixir.MyApp.Second"]]' ;;
     index_dynamic)roles='[[12,13,"Elixir.MyApp.Second"],[12,27,"Elixir.MyApp.First"],[13,64,"Elixir.MyApp.First"]]' ;;
     index_restrict)roles='[[12,13,"Elixir.MyApp.Second"],[12,41,"Elixir.MyApp.First"]]' ;;
     index_forward_default)roles='[[12,52,"Elixir.MyApp.Second"]]' ;;
     index_mixed)roles='[[11,52,"Elixir.MyApp.Second"]]' ;;
     index_default_good)roles='[[8,44,"Elixir.MyApp.First"]]' ;;
     index_arity)roles='[[11,28,"Elixir.MyApp.Second"]]' ;;
     index_nested_idx)roles='[[13,13,"Elixir.MyApp.Second"],[13,42,"Elixir.MyApp.First"]]' ;;
     index_correlate)roles='[[13,26,"Elixir.MyApp.Second"],[13,77,"Elixir.MyApp.First"]]' ;;
     index_explicit)roles='[[13,34,"Elixir.MyApp.Second"],[13,84,"Elixir.MyApp.First"]]' ;;
     loop_ok|loop_plain|loop_list)roles='[[11,13,"Elixir.MyApp.First"],[11,26,"Elixir.MyApp.Second"]]' ;;
     loop_single)roles='[[11,13,"Elixir.MyApp.First"]]' ;;
     loop_other)roles='[[13,59,"Elixir.MyApp.Second"]]' ;;
     carry|filtered|rows_carry|rows_filtered)roles='[[11,45,"Elixir.MyApp.First"],[12,48,"Elixir.MyApp.Second"],[12,62,"Elixir.MyApp.First"]]' ;;
     skip)roles='[[11,45,"Elixir.MyApp.First"],[12,48,"Elixir.MyApp.Second"]]' ;;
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
   for x in m num;do
     case "$k.$x" in
       loop_ok.*|loop_plain.*|loop_list.*|carry.m|rows_carry.m)printf '{:ok, {:first, :atom}}\n{:ok, {:second, :atom}}\n' ;;
       loop_single.*|skip.num|filtered.num|rows_filtered.num)echo '{:ok, {:first, :atom}}' ;;
       loop_other.*)printf '{:ok, {:second, :atom}}\n{:ok, {:second, :atom}}\n' ;;
       carry.num|rows_carry.num) : ;;
       eager.*|index_eager.*)printf 'fallback evaluated\n{:ok, {:second, :atom}}\n' ;;
       index_dynamic.num|index_restrict.num|index_saved.*|index_neg_alt.num|index_neg_lengths.num|index_dynamic_in.num|index_setting.*)echo '{:ok, {:first, :atom}}' ;;
       index_default_good.*|index_nested_idx.num|index_correlate.num|index_explicit.num)echo '{:ok, {:first, :atom}}' ;;
       index_final.*|index_fallback.*|index_uncertain.num|param.*|branch.num|keyword.*|keyword_bang.*|double.m|shadow.num|same_text.num|uncertain.num|certain.num|alt.num|optional.num)echo '{:ok, {:first, :atom}}' ;;
       *)echo '{:ok, {:second, :atom}}' ;;
     esac >expected
     for workers in 1 2 4;do
       env -i PATH=/unavailable X="$x" MOD=Elixir.Missing.Real EXN_WORKER_THREADS="$workers" "$pkg/target/debug/exnative-application" >actual 2>stderr
       test ! -s stderr
       diff -u expected actual
     done
   done
 done
 for k in "${bad[@]}";do
   if exn check "$k" "--$mode" --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr;then
     echo "accepted an invalid list selection in $k for $mode" >&2
     exit 1
   fi
   case "$k" in
     unbounded|absent|index_unbounded)sed 's/config\/runtime.exs/An application write/;s/:directory)/:callback)/' expected-unbounded-directory >expected ;;
     miss)sed 's/MyApp.Handler/Missing.Label/g;s/:handler)/:callback)/' expected-config-error >expected ;;
     index_read)sed 's/MyApp.Handler/Missing.Other/g;s/:handler)/:callback)/' expected-config-error >expected ;;
     saved_list_bad|empty_bad|bad_last|maybe|unknown|branch_bad|empty_forwarded|index_zero_bad|index_bad_default|index_bad_fetch|index_maybe|index_dynamic_bad|index_default_bad|index_independent|index_cross|loop|carry_bad|initial_bad|skip_bad|rows_carry_bad)sed 's/MyApp.Handler/Missing.Real/g;s/:handler)/:callback)/' expected-config-error >expected ;;
     *)exit 1;;
   esac
   tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
   diff -u expected actual
 done
done
)
