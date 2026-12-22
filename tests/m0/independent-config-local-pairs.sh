# A duplicate key shadows a named lookup. It never erases a tuple.
(
mkdir local-pairs
cp configured-handler/mix.exs expected-config-error local-pairs/
cd local-pairs
sed 's/MyApp.Handler/Missing.Handler/g' expected-config-error >expected-missing
for kind in literal prepend wrapper; do
  mkdir -p "$kind"/{lib,config}
  cp mix.exs "$kind/"
  cat >"$kind/config/config.exs" <<'EX'
import Config
config :my_app, :handler, MyApp.Second
EX
  {
    cat <<'EX'
defmodule MyApp.First do
  def run(label), do: {:ok, {:first, label}}
end
defmodule MyApp.Second do
  def run(label), do: {:ok, {:second, label}}
end
defmodule MyApp do
EX
    if [[ $kind = wrapper ]]; then
      echo '  def wrap(k, m), do: [{k, MyApp.First} | [{k, m}]]'
    fi
    echo '  def copied do'
    echo '    saved = Application.fetch_env!(:my_app, :handler)'
    case "$kind" in
      literal) echo '    opts = [{:callback, MyApp.First}, {:callback, saved}]' ;;
      prepend)
        echo '    base = [{:callback, saved}]'
        echo '    opts = [{:callback, MyApp.First} | base]' ;;
      wrapper) echo '    opts = wrap(:callback, saved)' ;;
    esac
    cat <<'EX'
    {:callback, mod} = List.last(opts)
    IO.inspect(apply(mod, :run, [:copied]))
  end
end
EX
  # parser corpus: captured config-local-pairs
  } >"$kind/lib/main.ex"
  capture_parser_source config-local-pairs "$kind/lib/main.ex"
  cp -R "$kind" "$kind-missing"
  sed -i 's/MyApp.Second/Missing.Handler/' "$kind-missing/config/config.exs"
  cp -R "$kind-missing" "$kind-first"
  sed -i 's/List.last(opts)/hd(opts)/' "$kind-first/lib/main.ex"
  # The value of the second pair can have a different atom set from
  # the first, even though the two tuples share their Rust storage.
  for via in endpoint pattern tail values map; do
    case "$via" in
      endpoint) pick="{:callback, mod} = List.last(opts)" ;;
      pattern) pick='[_, {:callback, mod}] = opts' ;;
      tail) pick='{:callback, mod} = hd(tl(opts))' ;;
      values) pick='mod = List.last(Keyword.get_values(opts, :callback))' ;;
      map) pick='mod = Map.fetch!(Map.new(opts), :callback)' ;;
    esac
    if [[ $via = endpoint ]]; then
      case_dir=$kind
      data="$kind-first"
    else
      case_dir="$kind-$via"
      cp -R "$kind" "$case_dir"
      sed -i "s/{:callback, mod} = List.last(opts)/$pick/" "$case_dir/lib/main.ex"
      grep -Fqx "    $pick" "$case_dir/lib/main.ex"
      cp -R "$case_dir" "$case_dir-missing"
      cp "$kind-missing/config/config.exs" "$case_dir-missing/config/"
      cp -R "$case_dir-missing" "$case_dir-data"
      # Swap the duplicate entries. The missing module is now data.
      case "$kind" in
        literal) swap='s/{:callback, MyApp.First}, {:callback, saved}/{:callback, saved}, {:callback, MyApp.First}/' ;;
        prepend) swap='/base = /s/:callback, saved/:callback, MyApp.First/; /opts = /s/:callback, MyApp.First/:callback, saved/' ;;
        wrapper) swap='s/{k, MyApp.First} | \[{k, m}/{k, m} | [{k, MyApp.First}/' ;;
      esac
      sed -i "$swap" "$case_dir-data/lib/main.ex"
      if cmp -s "$case_dir-missing/lib/main.ex" "$case_dir-data/lib/main.ex"; then
        echo "unchanged duplicate order in $case_dir-data" >&2
        exit 1
      fi
      data="$case_dir-data"
    fi
    for mode in native actor; do
      if exn check "$case_dir-missing" "--$mode" --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr; then
        echo "accepted missing callback in $case_dir for $mode" >&2
        exit 1
      fi
      tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
      diff -u expected-missing actual
      for which in second first; do
        src=$case_dir
        roles='[["config.exs",2,27,"Elixir.MyApp.Second"]]'
        if [[ $which = first ]]; then
          src=$data
          roles='[]'
        fi
        pkg="$src-$mode-out"
        exn emit-rust "$src" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
        jq -e --argjson roles "$roles" '
          [.[] | select(.config_receiver or .receiver_argument) |
            [(.file|split("/")[-1]),.line,.column,.atom]] == $roles
        ' "$pkg/source-aliases.json"
        case "$case_dir" in
          literal|prepend|wrapper|prepend-pattern|literal-tail|wrapper-values|prepend-map)
            build_independent_program "$pkg"
            printf '{:ok, {:%s, :copied}}\n' "$which" >expected
            for workers in 1 2 4; do
              env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
                "$pkg/target/debug/exnative-application" >actual 2>stderr
              test ! -s stderr
              diff -u expected actual
            done ;;
        esac
      done
    done
  done
done
)

# A key argument shadows a later literal only after substitution.
# Repeated alias tokens on the same line have different roles.
(
mkdir guarded-pairs
cp configured-handler/mix.exs expected-config-error guarded-pairs/
cd guarded-pairs
sed 's/MyApp.Handler/Missing.Live/g;s/:handler)/:map, key path [:x, :callback])/' expected-config-error >expected-error
for kind in write returned; do
  mkdir -p "$kind"/{lib,config}
  cp mix.exs "$kind/"
  cat >"$kind/config/config.exs" <<'EX'
import Config
config :my_app, :map, [{:x, %{callback: Missing.Old, label: MyApp.First}}]
EX
  {
    cat <<'EX'
defmodule MyApp.First do
  def run(label), do: {:ok, {:first, label}}
end
defmodule MyApp do
EX
    if [[ $kind = write ]]; then
      cat <<'EX'
  defp put(k), do: Application.put_env(:my_app, :map, [{k, %{callback: MyApp.First, label: MyApp.First}}, {:x, %{callback: Missing.Noise, label: MyApp.First}}])
  def copied do
    put(:x)
    {_, %{callback: mod}} = hd(Application.fetch_env!(:my_app, :map))
EX
    else
      cat <<'EX'
  defp rows(k), do: [{:x, %{callback: Missing.Noise, label: MyApp.First}}, {k, %{callback: Missing.Noise, label: MyApp.First}}, {:x, %{callback: MyApp.First, label: MyApp.First}}]
  def copied do
    Application.put_env(:my_app, :map, rows(:x))
    {_, %{callback: mod}} = List.last(Application.fetch_env!(:my_app, :map))
EX
    fi
    cat <<'EX'
    IO.inspect(apply(mod, :run, [:copied]))
  end
end
EX
  # parser corpus: captured config-local-pairs
  } >"$kind/lib/main.ex"
  capture_parser_source config-local-pairs "$kind/lib/main.ex"
  cp -R "$kind" "$kind-missing"
  sed -i 's/callback: MyApp.First/callback: Missing.Live/' "$kind-missing/lib/main.ex"
  col=$(awk 'NR == 5 { print index($0,"callback: MyApp.First") + length("callback: ") }' "$kind/lib/main.ex")
  test "$col" -gt 10
  for mode in native actor; do
    pkg="$kind-$mode-out"
    exn emit-rust "$kind" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
    jq -e --argjson col "$col" '
      [.[] | select(.receiver_argument or .config_receiver) |
        [(.file|split("/")[-1]),.line,.column,.atom]] == [["main.ex",5,$col,"Elixir.MyApp.First"]]
    ' "$pkg/source-aliases.json"
    build_independent_program "$pkg"
    echo '{:ok, {:first, :copied}}' >expected
    for workers in 1 2 4; do
      env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
        "$pkg/target/debug/exnative-application" >actual 2>stderr
      test ! -s stderr
      diff -u expected actual
    done
    if exn check "$kind-missing" "--$mode" --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr; then
      echo "accepted missing module after key substitution in $kind for $mode" >&2
      exit 1
    fi
    tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
    diff -u expected-error actual
  done
done
)

# Two arms can supply different keys at the same position. Keep the
# key with the value from that arm, including tuples built in a binding.
(
mkdir pair-branches
cp configured-handler/mix.exs expected-config-error pair-branches/
cd pair-branches
sed 's/MyApp.Handler/Missing.Handler/g' expected-config-error >expected-missing
for kind in choice unrelated bound put erased deleted symbolic symbolic_equal dynamic; do
  for via in map values; do
    src=$kind-$via
    mkdir -p "$src"/{config,lib}
    cp mix.exs "$src/"
    case "$kind" in
      unrelated|erased|deleted|symbolic_equal) module=Missing.Handler ;;
      *) module=MyApp.Second ;;
    esac
    # parser corpus: captured config-local-pairs
    printf 'import Config\nconfig :my_app, :handler, %s\n' "$module" >"$src/config/config.exs"
    capture_parser_source config-local-pairs "$src/config/config.exs"
    {
      cat <<'EX'
defmodule MyApp.First do
  def run, do: :first
end
defmodule MyApp.Second do
  def run, do: :second
end
defmodule MyApp do
EX
      if [[ $kind = symbolic || $kind = symbolic_equal ]]; then
        echo '  def update(k, saved), do: Keyword.put([{:callback, MyApp.First}, {:callback, saved}], k, MyApp.First)'
      fi
      cat <<'EX'
  def copied do
    saved = Application.fetch_env!(:my_app, :handler)
EX
      case "$kind" in
        choice|unrelated)
          key=callback; other=label
          if [[ $kind = unrelated ]]; then key=label; other=callback; fi
          cat <<EX
    opts = if System.get_env("PICK") do
      [{:callback, MyApp.First}, {:$key, saved}]
    else
      [{:callback, MyApp.First}, {:$other, MyApp.First}]
    end
EX
          ;;
        symbolic) echo '    opts = update(:level, saved)' ;;
        symbolic_equal) echo '    opts = update(:callback, saved)' ;;
        dynamic)
          echo '    key = if System.get_env("PICK"), do: :callback, else: :label'
          echo '    opts = [{:callback, MyApp.First}, {key, saved}]' ;;
        bound)
          echo '    pair = {:callback, saved}'
          echo '    opts = [{:callback, MyApp.First}, pair]' ;;
        put)
          echo '    opts = Keyword.put([{:callback, MyApp.First}, {:level, :info}], :callback, saved)' ;;
        erased)
          echo '    opts = Keyword.put([{:callback, saved}, {:level, :info}], :callback, MyApp.First)' ;;
        deleted)
          echo '    opts = Keyword.delete([{:callback, saved}, {:level, :info}], :callback)' ;;
      esac
      case "$via" in
        map) echo '    mod = Map.get(Map.new(opts), :callback, MyApp.First)' ;;
        values) echo '    mod = List.last(Keyword.get_values(opts, :callback), MyApp.First)' ;;
      esac
      printf '%s\n' '    IO.inspect(apply(mod, :run, []))' '  end' 'end'
    # parser corpus: captured config-local-pairs
    } >"$src/lib/main.ex"
    capture_parser_source config-local-pairs "$src/lib/main.ex"
    if [[ $module = MyApp.Second ]]; then
      cp -R "$src" "$src-missing"
      # parser corpus: captured config-local-pairs
      printf 'import Config\nconfig :my_app, :handler, Missing.Handler\n' >"$src-missing/config/config.exs"
      capture_parser_source config-local-pairs "$src-missing/config/config.exs"
    fi
    for mode in native actor; do
      roles='[]'
      if [[ $module = MyApp.Second ]]; then
        if exn check "$src-missing" "--$mode" --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr; then
          echo "accepted missing callback in $src for $mode" >&2
          exit 1
        fi
        tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
        diff -u expected-missing actual
        roles='[["config.exs",2,27,"Elixir.MyApp.Second"]]'
      fi
      pkg="$src-$mode-out"
      exn emit-rust "$src" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
      jq -e --argjson roles "$roles" '
        [.[] | select(.config_receiver) |
          [(.file|split("/")[-1]),.line,.column,.atom]] == $roles
      ' "$pkg/source-aliases.json"
      build_independent_program "$pkg"
      for choice in first second; do
        flags=()
        if [[ $choice = second ]]; then
          [[ $kind = choice || $kind = unrelated || $kind = dynamic ]] || continue
          flags=(PICK=1)
        fi
        case "$kind" in
          put|bound|symbolic) echo :second >expected ;;
          choice|dynamic) echo ":$choice" >expected ;;
          *) echo :first >expected ;;
        esac
        for workers in 1 2 4; do
          env -i PATH=/unavailable "${flags[@]}" EXN_WORKER_THREADS="$workers" \
            "$pkg/target/debug/exnative-application" >actual 2>stderr
          test ! -s stderr
          diff -u expected actual
        done
      done
    done
  done
done
)

# A conditional row can be absent. It cannot move a later guaranteed
# match to the front or an earlier guaranteed match to the back.
check_key_positions() (
local dir="key-positions-$1" key
case "$1" in
  finite) key='if System.get_env("PICK"), do: :callback, else: :label' ;;
  runtime) key='String.to_atom(System.get_env("PICK", "label"))' ;;
esac
mkdir "$dir"
cp configured-handler/mix.exs expected-config-error "$dir/"
cd "$dir"
sed 's/MyApp.Handler/Missing.Handler/g' expected-config-error >expected-missing
mkdir -p combined/{lib,config}
cp mix.exs combined/
cat >combined/config/config.exs <<'EX'
import Config
config :my_app, :handler, MyApp.Second
config :my_app, :data, Missing.Handler
EX
cat >header <<'EX'
defmodule MyApp.First do
  def run, do: :first
end
defmodule MyApp.Second do
  def run, do: :second
end
defmodule MyApp do
EX
cp header combined/lib/main.ex
echo '  def copied do' >calls
for shape in conditional_front conditional_back before after delete put hide; do
  case "$shape" in
    conditional_front) pairs='[{key, saved}, {:callback, MyApp.First}]' ;;
    conditional_back) pairs='[{:callback, MyApp.First}, {key, saved}]' ;;
    before) pairs='[{:callback, saved}, {key, MyApp.First}, {:callback, MyApp.First}]' ;;
    after) pairs='[{:callback, MyApp.First}, {key, MyApp.First}, {:callback, saved}]' ;;
    delete) pairs='Keyword.delete([{:callback, MyApp.First}, {:callback, saved}], key)' ;;
    put) pairs='Keyword.put([{:callback, MyApp.First}, {:callback, saved}], key, MyApp.First)' ;;
    hide) pairs='Keyword.put([{:callback, saved}, {:callback, MyApp.First}], key, MyApp.First)' ;;
  esac
  for via in first last map; do
    case "$via" in
      map) pick='Map.get(Map.new(opts), :callback, MyApp.First)' ;;
      *) pick="List.$via(Keyword.get_values(opts, :callback), MyApp.First)" ;;
    esac
    id=${shape}_$via
    case "$id" in
      after_last|after_map|before_first) absent=second present=second ;;
      conditional_front_first|conditional_back_last|conditional_back_map) absent=first present=second ;;
      delete_last|delete_map|put_last|put_map|hide_first) absent=second present=first ;;
      *) absent=first present=first ;;
    esac
    echo ":$absent" >>expected-absent
    echo ":$present" >>expected-present
    setting=data
    if [[ $absent = second || $present = second ]]; then setting=handler; fi
    mkdir -p "$id"/{lib,config}
    cp mix.exs "$id/"
    # parser corpus: captured config-local-pairs
    printf 'import Config\nconfig :my_app, :handler, Missing.Handler\n' >"$id/config/config.exs"
    capture_parser_source config-local-pairs "$id/config/config.exs"
    cat >body <<EX
    saved = Application.fetch_env!(:my_app, :handler)
    key = $key
    opts = $pairs
    mod = $pick
    IO.inspect(apply(mod, :run, []))
  end
EX
    # parser corpus: captured config-local-pairs
    { cat header; echo '  def copied do'; cat body; echo end; } >"$id/lib/main.ex"
    capture_parser_source config-local-pairs "$id/lib/main.ex"
    # Run every selector in one binary per target. A separate source
    # below checks its own diagnostic without another Cargo build.
    echo "    pick_$id()" >>calls
    {
      echo "  def pick_$id do"
      sed "s/:handler/:$setting/" body
    # parser corpus: captured config-local-pairs
    } >>combined/lib/main.ex
    for mode in native actor; do
      if [[ $setting = handler ]]; then
        if exn check "$id" "--$mode" --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr; then
          echo "accepted missing callback in $id for $mode" >&2
          exit 1
        fi
        tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
        diff -u expected-missing actual
      else
        pkg="$id-$mode-out"
        exn emit-rust "$id" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
        jq -e '[.[] | select(.config_receiver)] == []' "$pkg/source-aliases.json"
      fi
    done
  done
done
# parser corpus: captured config-local-pairs
{ cat calls; echo '  end'; echo end; } >>combined/lib/main.ex
capture_parser_source config-local-pairs combined/lib/main.ex
for mode in native actor; do
  pkg="combined-$mode-out"
  exn emit-rust combined "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
  jq -e '[.[] | select(.config_receiver) |
    [(.file|split("/")[-1]),.line,.column,.atom]] ==
    [["config.exs",2,27,"Elixir.MyApp.Second"]]' "$pkg/source-aliases.json"
  build_independent_program "$pkg"
  for flag in absent present; do
    flags=()
    if [[ $flag = present ]]; then flags=(PICK=callback); fi
    for workers in 1 2 4; do
      env -i PATH=/unavailable "${flags[@]}" EXN_WORKER_THREADS="$workers" \
        "$pkg/target/debug/exnative-application" >actual 2>stderr
      test ! -s stderr
      diff -u "expected-$flag" actual
    done
  done
done
)
check_key_positions finite
check_key_positions runtime

# Both copying each tuple and rebuilding its fields preserve the order
# of duplicate names. A changed field must not be mistaken for a copy.
(
mkdir copied-pairs
cp configured-handler/mix.exs expected-config-error copied-pairs/
cd copied-pairs
sed 's/MyApp.Handler/Missing.Handler/g' expected-config-error >expected-missing
for kind in tuple fields replaced; do
  case "$kind" in
    tuple) step='defp rebuild([item | tail]), do: [item | rebuild(tail)]' ;;
    fields) step='defp rebuild([{k, v} | tail]), do: [{k, v} | rebuild(tail)]' ;;
    replaced) step='defp rebuild([{k, _v} | tail]), do: [{k, MyApp.First} | rebuild(tail)]' ;;
  esac
  for via in first last map; do
    case "$via" in
      map) pick='Map.get(Map.new(opts), :callback, MyApp.First)' ;;
      *) pick="List.$via(Keyword.get_values(opts, :callback), MyApp.First)" ;;
    esac
    for order in early late; do
      src=$kind-$via-$order
      mkdir -p "$src"/{lib,config}
      cp mix.exs "$src/"
      if [[ $order = early ]]; then
        rows='[{:callback, saved}, {:callback, MyApp.First}]'
      else
        rows='[{:callback, MyApp.First}, {:callback, saved}]'
      fi
      # parser corpus: captured config-local-pairs
      cat >"$src/lib/main.ex" <<EX
defmodule MyApp.First do
  def run, do: :first
end
defmodule MyApp.Second do
  def run, do: :second
end
defmodule MyApp do
  defp rebuild([]), do: []
  $step
  def copied do
    saved = Application.fetch_env!(:my_app, :handler)
    base = $rows
    opts = rebuild(base)
    mod = $pick
    IO.inspect(apply(mod, :run, []))
  end
end
EX
      capture_parser_source config-local-pairs "$src/lib/main.ex"
      # parser corpus: captured config-local-pairs
      printf 'import Config\nconfig :my_app, :handler, Missing.Handler\n' >"$src/config/config.exs"
      capture_parser_source config-local-pairs "$src/config/config.exs"
      roles='[]'
      case "$kind-$via-$order" in
        replaced-*) ;;
        *-first-early|*-last-late|*-map-late)
          cp -R "$src" "$src-missing"
          sed -i 's/Missing.Handler/MyApp.Second/' "$src/config/config.exs"
          roles='[["config.exs",2,27,"Elixir.MyApp.Second"]]' ;;
      esac
      for mode in native actor; do
        if [[ $roles != '[]' ]]; then
          if exn check "$src-missing" "--$mode" --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr; then
            echo "missed copied callback in $src for $mode" >&2
            exit 1
          fi
          tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
          diff -u expected-missing actual
        fi
        pkg="$src-$mode-out"
        exn emit-rust "$src" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
        jq -e --argjson roles "$roles" '
          [.[] | select(.config_receiver or .receiver_argument) |
            [(.file|split("/")[-1]),.line,.column,.atom]] == $roles
        ' "$pkg/source-aliases.json"
        # Exercise both winners in the generated programs. Each selector
        # above also has its own source roles and diagnostic assertions.
        if [[ $via = last ]]; then
          build_independent_program "$pkg"
          if [[ $roles = '[]' ]]; then echo :first >expected; else echo :second >expected; fi
          for workers in 1 2 4; do
            env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
              "$pkg/target/debug/exnative-application" >actual 2>stderr
            test ! -s stderr
            diff -u expected actual
          done
        fi
      done
    done
  done
done
)
