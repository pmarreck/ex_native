# A write creates a new list. Each positional selection observes a
# particular snapshot, even when several rows hold identical aliases.
(
mkdir config-written-pairs
cp expected-config-error expected-unbounded-directory config-written-pairs/
cd config-written-pairs
cases=(written conditional first same last second empty before optional merged helper store wrap return_key empty_return new_key open_key open_default dynamic_key read_key lookup literal pair map_copy clear_first clear_second saved_outer saved_named saved_inner saved_same saved_equal saved_identical)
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
 sed -i '/^    opts =/i\    Application.put_env(:my_app, :map, [{:x, %{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First}}])' "$t"
 sed -i 's/MyApp.First/Missing.Noise/' "$cfg"
 case "$k" in
   saved_*)
     # The old callback is read before the write and invoked after it.
     # Align the old and new paths or module names independently.
     old=MyApp.Second; inner=Missing.Noise
     selector='Keyword.fetch!(Application.fetch_env!(:my_app, :map), :callback)'
     key='String.to_atom(System.get_env("KEY", "x"))'
     case "$k" in
       saved_named|saved_same|saved_identical) key=:x ;;
     esac
     case "$k" in
       saved_equal) old=MyApp.First ;;
       saved_inner|saved_same|saved_identical)
         selector='Map.fetch!(Keyword.fetch!(Application.fetch_env!(:my_app, :map), :x), :callback)'
         inner=MyApp.Second
         if [[ $k = saved_identical ]];then inner=MyApp.First;fi ;;
     esac
     cat >"$cfg" <<EX
import Config
config :my_app, :map, [{:callback, $old}, {:x, %{callback: $inner, next: MyApp.Second, retries: 3, label: MyApp.First}}]
EX
     sed -i '/^  def copied do/,$d' "$t"
     cat >>"$t" <<EX
  def wrap(k, m), do: [{k, m}]
  def copied do
    saved = $selector
    Application.put_env(:my_app, :map, wrap($key, %{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First}))
    opts = Application.fetch_env!(:my_app, :map)
    [{_, %{callback: mod}} | _] = opts
    IO.inspect(apply(saved, :run, [:old]))
    IO.inspect(apply(mod, :run, [:copied]))
  end
end
EX
     ;;
   clear_first|clear_second)
     # The empty write reaches this read but cannot supply either row.
     # The single written pair can only supply the first row.
     a=MyApp.Second; b=Missing.Noise; skip=""
     if [[ $k = clear_second ]];then a=Missing.Noise; b=MyApp.Second; skip="_, ";fi
     cat >"$cfg" <<EX
import Config
config :my_app, :map, [{:x, %{callback: $a, next: MyApp.Second, retries: 3, label: MyApp.First}}, {:y, %{callback: $b, next: MyApp.Second, retries: 3, label: MyApp.First}}]
EX
     sed -i '/^  def copied do/,$d' "$t"
     cat >>"$t" <<EX
  def wrap(k, m), do: [{k, m}]
  def copied do
    if System.get_env("FIRST"), do: :ok, else: Application.put_env(:my_app, :map, wrap(String.to_atom(System.get_env("KEY", "x")), %{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First}))
    if System.get_env("EMPTY"), do: Application.put_env(:my_app, :map, []), else: :ok
    opts = Application.fetch_env!(:my_app, :map)
    case opts do
      [${skip}{_, %{callback: mod}} | _] -> IO.inspect(apply(mod, :run, [:copied]))
      _ -> IO.inspect(:empty)
    end
  end
end
EX
     ;;
   store)sed -i '8i\  def put(m), do: Application.put_env(:my_app, :map, [{:x, m}])
9s/Application.put_env(:my_app, :map, \[{:x, \(.*\)}\])/put(\1)/' "$t";;
   wrap)sed -i '8i\  def wrap(m), do: [{:x, m}]
9s/\[{:x, \(.*\)}\]/wrap(\1)/' "$t";;
   return_key|empty_return|new_key|open_key|open_default)sed -i '8i\  def wrap(k, m), do: [{k, m}]
9s/\[{:x, \(.*\)}\]/wrap(:x, \1)/' "$t"
     if [[ $k = open_key || $k = open_default ]];then
       sed -i '10s/wrap(:x/wrap(String.to_atom(System.get_env("KEY", "x"))/;12s/{:x,/{_,/' "$t"
     fi
     if [[ $k = empty_return || $k = open_key ]];then sed -i '2s/\[.*\]/[]/' "$cfg";fi
     if [[ $k = new_key ]];then sed -i '10s/wrap(:x/wrap(:y/;12s/{:x,/{:y,/' "$t";fi;;
   dynamic_key)sed -i '9i\    k = if System.get_env("NEXT"), do: :y, else: :x
9s/{:x,/{k,/
11s/{:x,/{_,/' "$t";;
   read_key)sed -i '11c\    [{:x, m} | _] = opts\n    key = if System.get_env("NEXT"), do: :next, else: :callback\n    mod = Map.fetch!(m, key)' "$t";;
   lookup)sed -i '11c\    mod = Map.fetch!(Keyword.fetch!(opts, :x), :callback)' "$t";;
   literal)sed -i '9s/Application.put_env(:my_app, :map, \(.*\))/pairs = \1\n    Application.put_env(:my_app, :map, pairs)/' "$t";;
   pair)sed -i '9s/Application.put_env(:my_app, :map, \[\(.*\)\])/p = \1\n    Application.put_env(:my_app, :map, [p])/' "$t";;
   map_copy)sed -i '9s/Application.put_env(:my_app, :map, \[{:x, \(.*\)}\])/m = \1\n    Application.put_env(:my_app, :map, [{:x, m}])/' "$t";;
   merged)
     sed -i '9d' "$t"
     sed -i 's/Missing.Noise/MyApp.First/;2s/]$/, {:x, %{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First}}]/' "$cfg"
     echo 'config :my_app, :map, [z: %{callback: Missing.Noise, next: MyApp.Second, retries: 3, label: MyApp.First}]' >>"$cfg";;
   helper)
     sed -i 's/Missing.Noise/MyApp.First/' "$cfg"
     sed -i '9c\    m = %{callback: Missing.Noise, next: MyApp.Second, retries: 3, label: MyApp.First}\n    Application.put_env(:my_app, :map, [{:z, m}, {:x, %{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First}}])
11s/\[{:x,/[_, {:x,/' "$t";;
   before) sed -i '9h;9d;10G' "$t"; sed -i 's/Missing.Noise/MyApp.First/' "$cfg"; sed -i 's/callback: MyApp.First/callback: Missing.Noise/' "$t";;
   conditional|optional)
      sed -i 's/^    Application.put_env/    if System.get_env("NEXT"), do: :ok, else: Application.put_env/' "$t"
      if [[ $k = conditional ]];then
        sed -i 's/Missing.Noise/MyApp.Second/' "$cfg"
      else
        sed -i 's/Missing.Noise/MyApp.Second/;2s/]$/, {:x, %{callback: MyApp.Second, next: MyApp.Second, retries: 3, label: MyApp.First}}]/' "$cfg"
      fi;;
   first|same) sed -i '9s/])$/, {:x, %{callback: Missing.Noise, next: MyApp.Second, retries: 3, label: MyApp.First}}])/' "$t"
     if [[ $k = same ]];then sed -i 's/Missing.Noise/MyApp.First/' "$t";fi;;
   second|last) sed -i '9s/\[/[{:x, %{callback: Missing.Noise, next: MyApp.Second, retries: 3, label: MyApp.First}}, /' "$t"
     if [[ $k = last ]];then sed -i 's/\[{:x, %{callback: mod}} | _\] = opts/{:x, %{callback: mod}} = List.last(opts)/' "$t";else sed -i '11s/\[{:x,/[_, {:x,/' "$t";fi;;
   empty) sed -i '2s/\[.*\]/[]/' "$cfg";;
 esac
 # Check the distinguishing source text before cloning the failure
 # control. Refactoring a template must not silently drop a variation.
 case "$k" in
   store) grep -Fq 'put(%{callback:' "$t" ;;
   wrap) grep -Fq 'wrap(%{callback:' "$t" ;;
   return_key|empty_return) grep -Fq 'wrap(:x, %{' "$t" ;;
   new_key) grep -Fq 'wrap(:y, %{' "$t"; grep -Fq '[{:y, %{callback: mod}}' "$t" ;;
   open_key|open_default) grep -Fq 'wrap(String.to_atom(System.get_env("KEY", "x"))' "$t"
     grep -Fq '[{_, %{callback: mod}}' "$t" ;;
   dynamic_key) grep -Fq '[{k, %{' "$t"; grep -Fq '[{_, %{callback: mod}}' "$t" ;;
   read_key) grep -Fq 'Map.fetch!(m, key)' "$t" ;;
   lookup) grep -Fq 'Keyword.fetch!(opts, :x)' "$t" ;;
   literal) grep -Fq ':map, pairs)' "$t" ;;
   pair) grep -Fq ':map, [p])' "$t" ;;
   map_copy) grep -Fq '[{:x, m}]' "$t" ;;
   merged) grep -Fq '[z: %{callback: Missing.Noise' "$cfg" ;;
   helper|second) grep -Fq '[_, {:x, %{callback: mod}}' "$t" ;;
   last) grep -Fq 'List.last(opts)' "$t" ;;
   first) grep -Fq '}, {:x, %{callback: Missing.Noise' "$t" ;;
   same) grep -Fq '}, {:x, %{callback: MyApp.First' "$t" ;;
   conditional|optional) grep -Fq 'else: Application.put_env' "$t" ;;
   before) grep -Fq 'callback: Missing.Noise' "$t" ;;
 esac
 case "$k" in
   optional) grep -Fq '}, {:x, %{callback: MyApp.Second' "$cfg" ;;
   empty|empty_return|open_key) grep -Fxq 'config :my_app, :map, []' "$cfg" ;;
   open_default|return_key) grep -Fq 'callback: Missing.Noise' "$cfg" ;;
 esac
 cp -R "$k" "$k-missing"
 if [[ $k = clear_second ]];then
   sed -i 's/callback: MyApp.Second/callback: Missing.Live/' "$k-missing/config/config.exs"
 elif [[ $k = before || $k = merged ]];then
   sed -i '2s/callback: MyApp.First/callback: Missing.Live/' "$k-missing/config/config.exs"
 else
   sed -i 's/callback: MyApp.First/callback: Missing.Live/' "$k-missing/lib/main.ex"
 fi
 grep -Fq 'callback: Missing.Live' "$k-missing/lib/main.ex" "$k-missing/config/config.exs"
done
# Reading after a delete can return a default. An empty list is present,
# and deleting after a snapshot cannot change the value already read.
for k in delete_first delete_second delete_only delete_after delete_clear;do
 cases+=("$k")
 cp -R clear_first "$k"
 t="$k/lib/main.ex";cfg="$k/config/config.exs"
 sed -i 's/Application.put_env(:my_app, :map, \[\])/Application.delete_env(:my_app, :map)/;s/Application.fetch_env!(:my_app, :map)/Application.get_env(:my_app, :map, [{:x, %{callback: MyApp.Fallback, next: MyApp.Second, retries: 3, label: MyApp.First}}])/' "$t"
 grep -Fq 'Application.delete_env(' "$t"
 grep -Fq 'Application.get_env(' "$t"
 case "$k" in
   delete_second)
     sed -i '/^    opts =/s/{:x, /{:x, %{callback: Missing.Idle, next: MyApp.Second, retries: 3, label: MyApp.First}}, {:y, /;s/\[{_, %{callback: mod}}/[_, {_, %{callback: mod}}/' "$t"
     sed -i '2s/Missing.Noise/MyApp.First/' "$cfg"
     grep -Fq '[_, {_, %{callback: mod}}' "$t" ;;
   delete_only|delete_clear)
     sed -i '/^    if System.get_env("FIRST")/d; /^    if System.get_env("EMPTY")/c\    Application.delete_env(:my_app, :map)' "$t"
     if [[ $k = delete_clear ]];then
       sed -i '/^    opts =/i\    Application.put_env(:my_app, :map, [])
       s/MyApp.Fallback/Missing.Dead/' "$t"
     fi ;;
   delete_after)
     sed -i '/^    if System.get_env/d; /^    opts =/a\    Application.delete_env(:my_app, :map)
       s/MyApp.Fallback/Missing.Dead/' "$t" ;;
 esac
 cat >>"$t" <<'EX'
defmodule MyApp.Fallback do
  def run(label), do: {:ok, {:fallback, label}}
end
EX
 cp -R "$k" "$k-missing"
 case "$k" in
   delete_after) sed -i '2s/callback: MyApp.Second/callback: Missing.Live/' "$k-missing/config/config.exs" ;;
   delete_clear) sed -i '/^    Application.put_env/d; s/Missing.Dead/Missing.Live/' "$k-missing/lib/main.ex" ;;
   *) sed -i 's/callback: MyApp.Fallback/callback: Missing.Live/' "$k-missing/lib/main.ex" ;;
 esac
 grep -Fq 'callback: Missing.Live' "$k-missing/config/config.exs" "$k-missing/lib/main.ex"
done
# A result may be a pair or an atom. Keep the map's own location
# through expansion, including when a conditional reverses its arms.
for k in arm_if arm_unless arm_case arm_cond arm_nested arm_pair;do
 cases+=("$k")
 cp -R open_default "$k"
 t="$k/lib/main.ex"
 sed -i '/^    Application.put_env/,$d' "$t"
 first='{:x, %{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First}}'
 second='{:x, %{callback: MyApp.Second, next: MyApp.Second, retries: 3, label: MyApp.First}}'
 case "$k" in
   arm_if|arm_unless) printf '    p = %s System.get_env("NEXT"), do: :noise, else: %s\n' "${k#arm_}" "$first" ;;
   arm_case) printf '    p = case System.get_env("NEXT") do\n      nil -> %s\n      _ -> :noise\n    end\n' "$first" ;;
   arm_cond) printf '    p = cond do\n      System.get_env("NEXT") -> :noise\n      true -> %s\n    end\n' "$first" ;;
   arm_nested) printf '    p = if System.get_env("NEXT"), do: :noise, else: (if System.get_env("OTHER"), do: :idle, else: %s)\n' "$first" ;;
   arm_pair) printf '    p = if System.get_env("NEXT"), do: %s, else: %s\n' "$second" "$first" ;;
 esac >>"$t"
 cat >>"$t" <<'EX'
    Application.put_env(:my_app, :map, [p])
    opts = Application.fetch_env!(:my_app, :map)
    case opts do
      [{_, %{callback: mod}} | _] -> IO.inspect(apply(mod, :run, [:copied]))
      _ -> IO.inspect(:noise)
    end
  end
end
EX
 cp -R "$k" "$k-missing"
 sed -i 's/callback: MyApp.First/callback: Missing.Live/' "$k-missing/lib/main.ex"
 grep -Fq 'callback: Missing.Live' "$k-missing/lib/main.ex"
done
# A conditional first assignment can leave the setting absent without
# any delete. A required first assignment makes its default unreachable.
for k in no_initial always_written;do
 cases+=("$k")
 cp -R delete_first "$k"
 t="$k/lib/main.ex"
 # parser corpus: captured config-written-pairs
 printf 'import Config\n' >"$k/config/config.exs"
 capture_parser_source config-written-pairs "$k/config/config.exs"
 sed -i '/Application.delete_env/d' "$t"
 if [[ $k = always_written ]];then
   sed -i 's/if System.get_env("FIRST"), do: :ok, else: //;s/callback: MyApp.Fallback/callback: Missing.Dead/' "$t"
   grep -Fq 'callback: Missing.Dead' "$t"
 fi
 cp -R "$k" "$k-missing"
 if [[ $k = always_written ]];then
   sed -i 's/callback: MyApp.First/callback: Missing.Live/' "$k-missing/lib/main.ex"
 else
   sed -i 's/callback: MyApp.Fallback/callback: Missing.Live/' "$k-missing/lib/main.ex"
 fi
 grep -Fq 'callback: Missing.Live' "$k-missing/lib/main.ex"
done
for k in saved_helper saved_duplicate saved_collected;do
 cases+=("$k")
 cp -R saved_outer "$k"
 t="$k/lib/main.ex";cfg="$k/config/config.exs"
 case "$k" in
   saved_helper)
     sed -i '/^  def copied do/i\  def choose(opts, key), do: Keyword.fetch!(opts, key)
       /^    saved =/s/Keyword.fetch!/choose/' "$t"
     grep -Fq 'saved = choose(' "$t" ;;
   saved_duplicate)
     sed -i 's/{:callback, MyApp.Second}/{:callback, MyApp.Second}, {:callback, Missing.Dead}/' "$cfg"
     grep -Fq '{:callback, Missing.Dead}' "$cfg" ;;
   saved_collected)
     sed -i 's/{:callback, MyApp.Second}/{:callback, Missing.Dead}, {:callback, MyApp.Second}/' "$cfg"
     sed -i '/^    saved =/c\    saved = Map.fetch!(Map.new(Application.fetch_env!(:my_app, :map)), :callback)' "$t"
     grep -Fq 'saved = Map.fetch!(Map.new(' "$t" ;;
 esac
 cp -R "$k" "$k-missing"
 sed -i 's/{:callback, MyApp.Second}/{:callback, Missing.Live}/' "$k-missing/config/config.exs"
 grep -Fq '{:callback, Missing.Live}' "$k-missing/config/config.exs"
done
for k in saved_outer saved_named saved_same saved_inner;do
 cp -R "$k" "$k-old"
 case "$k" in
   saved_outer|saved_named) sed -i 's/{:callback, MyApp.Second}/{:callback, Missing.Live}/' "$k-old/config/config.exs" ;;
   *) sed -i 's/callback: MyApp.Second/callback: Missing.Live/' "$k-old/config/config.exs" ;;
 esac
 grep -Fq Missing.Live "$k-old/config/config.exs"
done
# Project different fields from two snapshots after the second read.
# The first list may itself come from a write. Identical module names
# must retain just the two selected locations.
for k in view_pair view_named view_equal view_maybe view_helper view_default view_stores;do
 cases+=("$k")
 cp -R open_default "$k"
 t="$k/lib/main.ex";cfg="$k/config/config.exs"
 sed -i 's/callback: Missing.Noise, next: MyApp.Second/callback: MyApp.Second, next: Missing.OldNoise/' "$cfg"
 sed -i '10i\    previous = Application.fetch_env!(:my_app, :map)
10s/callback: MyApp.First, next: MyApp.Second/callback: Missing.NewNoise, next: MyApp.First/
12c\    [{_, %{callback: saved}} | _] = previous\n    [{_, %{next: mod}} | _] = opts\n    IO.inspect(apply(saved, :run, [:old]))' "$t"
 case "$k" in
   view_named|view_equal)
     sed -i 's/String.to_atom(System.get_env("KEY", "x"))/:x/' "$t"
     if [[ $k = view_equal ]];then
       sed -i 's/Missing.OldNoise/MyApp.First/;s/MyApp.Second/MyApp.First/' "$cfg"
       sed -i 's/Missing.NewNoise/MyApp.First/' "$t"
     fi ;;
   view_maybe)
     sed -i '11s/    Application/    if System.get_env("NEXT"), do: :ok, else: Application/' "$t"
     sed -i 's/Missing.OldNoise/MyApp.Second/' "$cfg" ;;
   view_helper)
     sed -i '10,12s/Application.fetch_env!(:my_app, :map)/get()/;9i\  def get, do: Application.fetch_env!(:my_app, :map)' "$t" ;;
   view_default)
     sed -i '11c\    Application.delete_env(:my_app, :map)
12c\    opts = Application.get_env(:my_app, :map, [{:x, %{callback: Missing.NewNoise, next: MyApp.First, retries: 3, label: MyApp.First}}])' "$t" ;;
   view_stores)
     sed -i '10i\    Application.put_env(:my_app, :map, [{:x, %{callback: MyApp.Second, next: Missing.Dead, retries: 3, label: MyApp.First}}])' "$t"
     sed -i 's/callback: MyApp.Second/callback: Missing.Old/' "$cfg" ;;
 esac
 cp -R "$k" "$k-missing"
 sed -i 's/next: MyApp.First/next: Missing.Live/' "$k-missing/lib/main.ex"
 grep -Fq 'next: Missing.Live' "$k-missing/lib/main.ex"
done
# A helper can receive an eager default as an argument or perform
# two separate writes. Each invocation has its own inputs.
for k in view_arg view_twice view_closure view_calls view_literal_calls;do
 cases+=("$k")
 from=view_default
 if [[ $k = *calls ]];then from=view_stores;fi
 cp -R "$from" "$k"
 t="$k/lib/main.ex"
 case "$k" in
   view_arg|view_twice)
     sed -i '12s/opts = Application.get_env(:my_app, :map, /opts = get(/;9i\  def get(d), do: Application.get_env(:my_app, :map, d)' "$t"
     if [[ $k = view_twice ]];then
       sed -i '11s/Application.fetch_env!(:my_app, :map)/get([{:x, %{callback: Missing.OldDefault, next: Missing.Dead, retries: 3, label: MyApp.First}}])/' "$t"
     fi ;;
   view_closure)
     sed -i '12s/opts = \(.*\)/read = fn -> \1 end\n    opts = read.()/' "$t" ;;
   *calls)
     sed -i '10,12s/Application.put_env(:my_app, :map, /write(/;9i\  def write(v), do: Application.put_env(:my_app, :map, v)' "$t"
     if [[ $k = view_literal_calls ]];then sed -i 's/String.to_atom(System.get_env("KEY", "x"))/:x/' "$t";fi ;;
 esac
 cp -R "$k" "$k-missing"
 sed -i 's/next: MyApp.First/next: Missing.Live/' "$k-missing/lib/main.ex"
 grep -Fq 'next: Missing.Live' "$k-missing/lib/main.ex"
done
# A bounded key may be supplied to the getter by the caller.
for k in view_key view_app;do
 cases+=("$k")
 cp -R view_helper "$k"
 t="$k/lib/main.ex"
 if [[ $k = view_key ]];then
   sed -i '9c\  def get(k), do: Application.fetch_env!(:my_app, k)
     11,13s/get()/get(:map)/' "$t"
 else
   sed -i '9c\  def get(app, k), do: Application.fetch_env!(app, k)
     11,13s/get()/get(:my_app, :map)/' "$t"
 fi
 cp -R "$k" "$k-missing"
 sed -i 's/next: MyApp.First/next: Missing.Live/' "$k-missing/lib/main.ex"
 grep -Fq 'next: Missing.Live' "$k-missing/lib/main.ex"
done
cp -R view_pair view_before
sed -i 's/callback: MyApp.Second/callback: Missing.Live/' view_before/config/config.exs
cp -R view_maybe view_skip
sed -i 's/next: MyApp.Second/next: Missing.Live/' view_skip/config/config.exs
cp -R written unrestricted
sed -i 's/callback: MyApp.First/callback: String.to_atom(System.get_env("HANDLER", "Elixir.MyApp.First"))/' unrestricted/lib/main.ex
cp -R conditional fallback-missing
sed -i '2s/callback: MyApp.Second/callback: Missing.Live/' fallback-missing/config/config.exs
cp -R return_key unrestricted-helper
sed -i 's/callback: MyApp.First/callback: String.to_atom(System.get_env("HANDLER", "Elixir.MyApp.First"))/' unrestricted-helper/lib/main.ex
cp -R open_key open-unbounded
sed -i 's/callback: MyApp.First/callback: String.to_atom(System.get_env("HANDLER", "Elixir.MyApp.First"))/' open-unbounded/lib/main.ex
cp -R read_key next-missing
sed -i 's/next: MyApp.Second/next: Missing.Live/' next-missing/lib/main.ex
for mode in native actor;do
 for k in "${cases[@]}";do
   pkg="$k-$mode-out"
   exn emit-rust "$k" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
   roles='[["main.ex",9,58,"Elixir.MyApp.First"]]'
   case "$k" in
     view_arg|view_twice) roles='[["config.exs",2,41,"Elixir.MyApp.Second"],["main.ex",13,58,"Elixir.MyApp.First"]]' ;;
     view_closure) roles='[["config.exs",2,41,"Elixir.MyApp.Second"],["main.ex",12,95,"Elixir.MyApp.First"]]' ;;
     view_calls) roles='[["main.ex",11,29,"Elixir.MyApp.Second"],["main.ex",13,96,"Elixir.MyApp.First"]]' ;;
     view_literal_calls) roles='[["main.ex",11,29,"Elixir.MyApp.Second"],["main.ex",13,56,"Elixir.MyApp.First"]]' ;;
     view_pair) roles='[["config.exs",2,41,"Elixir.MyApp.Second"],["main.ex",11,125,"Elixir.MyApp.First"]]' ;;
     view_named) roles='[["config.exs",2,41,"Elixir.MyApp.Second"],["main.ex",11,85,"Elixir.MyApp.First"]]' ;;
     view_equal) roles='[["config.exs",2,41,"Elixir.MyApp.First"],["main.ex",11,80,"Elixir.MyApp.First"]]' ;;
     view_maybe) roles='[["config.exs",2,41,"Elixir.MyApp.Second"],["config.exs",2,61,"Elixir.MyApp.Second"],["main.ex",11,167,"Elixir.MyApp.First"]]' ;;
     view_key|view_app|view_helper) roles='[["config.exs",2,41,"Elixir.MyApp.Second"],["main.ex",12,125,"Elixir.MyApp.First"]]' ;;
     view_default) roles='[["config.exs",2,41,"Elixir.MyApp.Second"],["main.ex",12,89,"Elixir.MyApp.First"]]' ;;
     view_stores) roles='[["main.ex",10,58,"Elixir.MyApp.Second"],["main.ex",12,125,"Elixir.MyApp.First"]]' ;;
     saved_helper) roles='[["config.exs",2,36,"Elixir.MyApp.Second"],["main.ex",12,101,"Elixir.MyApp.First"]]' ;;
     saved_collected) roles='[["config.exs",2,63,"Elixir.MyApp.Second"],["main.ex",11,101,"Elixir.MyApp.First"]]' ;;
     saved_duplicate|saved_outer) roles='[["config.exs",2,36,"Elixir.MyApp.Second"],["main.ex",11,101,"Elixir.MyApp.First"]]' ;;
     saved_equal) roles='[["config.exs",2,36,"Elixir.MyApp.First"],["main.ex",11,101,"Elixir.MyApp.First"]]' ;;
     saved_named) roles='[["config.exs",2,36,"Elixir.MyApp.Second"],["main.ex",11,61,"Elixir.MyApp.First"]]' ;;
     saved_inner) roles='[["config.exs",2,68,"Elixir.MyApp.Second"],["main.ex",11,101,"Elixir.MyApp.First"]]' ;;
     saved_same) roles='[["config.exs",2,68,"Elixir.MyApp.Second"],["main.ex",11,61,"Elixir.MyApp.First"]]' ;;
     saved_identical) roles='[["config.exs",2,68,"Elixir.MyApp.First"],["main.ex",11,61,"Elixir.MyApp.First"]]' ;;
     arm_if) roles='[["main.ex",10,71,"Elixir.MyApp.First"]]' ;;
     arm_unless) roles='[["main.ex",10,75,"Elixir.MyApp.First"]]' ;;
     arm_case) roles='[["main.ex",11,31,"Elixir.MyApp.First"]]' ;;
     arm_cond) roles='[["main.ex",12,32,"Elixir.MyApp.First"]]' ;;
     arm_nested) roles='[["main.ex",10,117,"Elixir.MyApp.First"]]' ;;
     arm_pair) roles='[["main.ex",10,57,"Elixir.MyApp.Second"],["main.ex",10,148,"Elixir.MyApp.First"]]' ;;
     no_initial) roles='[["main.ex",10,144,"Elixir.MyApp.First"],["main.ex",11,65,"Elixir.MyApp.Fallback"]]' ;;
     always_written) roles='[["main.ex",10,101,"Elixir.MyApp.First"]]' ;;
     delete_first) roles='[["config.exs",2,41,"Elixir.MyApp.Second"],["main.ex",10,144,"Elixir.MyApp.First"],["main.ex",12,65,"Elixir.MyApp.Fallback"]]' ;;
     delete_second) roles='[["config.exs",2,126,"Elixir.MyApp.First"],["main.ex",12,150,"Elixir.MyApp.Fallback"]]' ;;
     delete_only) roles='[["main.ex",11,65,"Elixir.MyApp.Fallback"]]' ;;
     delete_after) roles='[["config.exs",2,41,"Elixir.MyApp.Second"]]' ;;
     delete_clear) roles='[]' ;;
     clear_first) roles='[["config.exs",2,41,"Elixir.MyApp.Second"],["main.ex",10,144,"Elixir.MyApp.First"]]' ;;
     clear_second) roles='[["config.exs",2,127,"Elixir.MyApp.Second"]]' ;;
     store) roles='[["main.ex",10,21,"Elixir.MyApp.First"]]' ;;
     wrap|dynamic_key) roles='[["main.ex",10,57,"Elixir.MyApp.First"]]' ;;
     return_key|empty_return|new_key) roles='[["main.ex",10,61,"Elixir.MyApp.First"]]' ;;
     open_key|open_default) roles='[["main.ex",10,101,"Elixir.MyApp.First"]]' ;;
     read_key) roles='[["main.ex",9,58,"Elixir.MyApp.First"],["main.ex",9,77,"Elixir.MyApp.Second"]]' ;;
     literal) roles='[["main.ex",9,31,"Elixir.MyApp.First"]]' ;;
     pair) roles='[["main.ex",9,26,"Elixir.MyApp.First"]]' ;;
     map_copy) roles='[["main.ex",9,21,"Elixir.MyApp.First"]]' ;;
     second|last) roles='[["main.ex",9,144,"Elixir.MyApp.First"]]' ;;
     helper) roles='[["main.ex",10,67,"Elixir.MyApp.First"]]' ;;
     before|merged) roles='[["config.exs",2,41,"Elixir.MyApp.First"]]' ;;
     conditional|optional) roles='[["config.exs",2,41,"Elixir.MyApp.Second"],["main.ex",9,100,"Elixir.MyApp.First"]]' ;;
   esac
   jq -e --argjson roles "$roles" '
     [.[] | select(.config_receiver or .receiver_argument) |
      [(.file|split("/")[-1]),.line,.column,.atom]] | sort == $roles
   ' "$pkg/source-aliases.json"
   build_independent_program "$pkg"
   choices=(first second)
   if [[ $k = clear_* || $k = delete_first || $k = delete_second ]];then choices+=(empty);fi
   if [[ $k = arm_nested ]];then choices+=(other);fi
   for choice in "${choices[@]}";do
     flag=()
     if [[ $choice = second ]];then
       case "$k" in
         no_initial|clear_first|clear_second|delete_first|delete_second) flag=(FIRST=1) ;;
         view_maybe|arm_*|optional|conditional|read_key|dynamic_key) flag=(NEXT=1) ;;
         saved_outer|saved_inner|saved_equal|open_key|open_default) flag=(KEY=y) ;;
         *) continue ;;
       esac
     fi
     result=$choice
     if [[ $k = dynamic_key || $k = open_key || $k = open_default || $k = saved_* ]];then result=first;fi
     if [[ $choice = empty ]];then flag=(EMPTY=1);fi
     case "$k:$choice" in
       arm_unless:second) result=first ;;
       arm_unless:first|arm_if:second|arm_case:second|arm_cond:second|arm_nested:second) result=noise ;;
       arm_nested:other) flag=(OTHER=1); result=noise ;;
       no_initial:second|delete_only:*|delete_first:empty|delete_second:empty) result=fallback ;;
       delete_after:*) result=second ;;
       delete_second:second) result=first ;;
       delete_clear:*|delete_second:first|clear_second:first) result=empty ;;
     esac
     if [[ $result = noise ]];then
       echo ':noise' >expected
     elif [[ $result = empty ]];then
       echo ':empty' >expected
     else
       {
         case "$k" in
           view_equal|saved_equal|saved_identical) echo '{:ok, {:first, :old}}' ;;
           view_*|saved_*) echo '{:ok, {:second, :old}}' ;;
         esac
         printf '{:ok, {:%s, :copied}}\n' "$result"
       } >expected
     fi
     for workers in 1 2 4;do
       env -i PATH=/unavailable "${flag[@]}" EXN_WORKER_THREADS="$workers" "$pkg/target/debug/exnative-application" >actual 2>stderr
       test ! -s stderr
       diff -u expected actual
     done
   done
 done
 for k in "${cases[@]/%/-missing}" unrestricted fallback-missing unrestricted-helper next-missing open-unbounded saved_outer-old saved_named-old saved_same-old saved_inner-old view_before view_skip;do
   if exn check "$k" "--$mode" --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr;then
     echo "accepted an invalid keyword row in $k for $mode" >&2
     exit 1
   fi
   if [[ $k = unrestricted || $k = unrestricted-helper ]];then
     sed 's|config/runtime.exs|An application write|;s/:directory)/:map, key path [:x, :callback])/' expected-unbounded-directory >expected
   elif [[ $k = open-unbounded ]];then
     sed 's|config/runtime.exs|An application write|;s/:directory)/:map, key path [:callback])/' expected-unbounded-directory >expected
   elif [[ $k = always_written-missing || $k = saved_helper-missing || $k = saved_collected-missing || $k = saved_duplicate-missing || $k = open_key-missing || $k = open_default-missing || $k = clear_first-missing || $k = saved_outer-old || $k = saved_named-old || $k = saved_outer-missing || $k = saved_inner-missing || $k = saved_equal-missing ]];then
     sed 's/MyApp.Handler/Missing.Live/g;s/:handler)/:map, key path [:callback])/' expected-config-error >expected
   elif [[ $k = new_key-missing || $k = clear_second-missing || $k = delete_second-missing ]];then
     sed 's/MyApp.Handler/Missing.Live/g;s/:handler)/:map, key path [:y, :callback])/' expected-config-error >expected
   elif [[ $k = view_key-missing || $k = view_app-missing || $k = view_calls-missing || $k = view_pair-missing || $k = view_maybe-missing || $k = view_helper-missing || $k = view_stores-missing ]];then
     sed 's/MyApp.Handler/Missing.Live/g;s/:handler)/:map, key path [:next])/' expected-config-error >expected
   elif [[ $k = next-missing || $k = view_*-missing || $k = view_skip ]];then
     sed 's/MyApp.Handler/Missing.Live/g;s/:handler)/:map, key path [:x, :next])/' expected-config-error >expected
   else
     sed 's/MyApp.Handler/Missing.Live/g;s/:handler)/:map, key path [:x, :callback])/' expected-config-error >expected
   fi
   tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
   diff -u expected actual
 done
done
)
