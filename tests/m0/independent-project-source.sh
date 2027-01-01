#!/usr/bin/env bash
# Compile each program from the same source in two isolated builds. Include
# stderr in the comparison, especially for IO.warn with explicit frames.
set -euo pipefail
# Every comparison entry must compile under the normal branch policy.
unset EXN_ALLOW_MISSING_ELSE
mode=$1
shift
if [[ $mode == rust ]]; then
  cp "$1"/*.ex .
  shift
  export RUSTFLAGS="-L native=$1 -L native=$2"
  shift 2
fi
mkdir "$out"
export HOME=$PWD
# Each public function of uncaught-key.ex and main-exits.ex without arguments,
# except run/0, stops on an error or exit. Elixir's side takes them from the compiled module, and
# the other side from the source. Each writes its list, so the comparison
# fails if one side misses a case.
compiled_cases() {
  elixir -pa "$1" -e "for {name, 0} <- $2.__info__(:functions), do: IO.puts(name)"
}
source_cases() {
  sed -nE 's/^ *def +([a-z_][A-Za-z0-9_]*[?!]?) *(\( *\))?( +do|,|$).*/\1/p' "$1"
}
# Only an actor program can start the process of these.
watching='child|raised|converted|watched|chosen'
# Only a process of an actor program has an identity.
identified='own_process|own_process_kept|same_process|another_process|same_process_kept|another_process_kept'
target_cases() {
  if [[ $1 == native ]]; then grep -vxE "run|$watching|$identified"; else grep -vx run; fi | LC_ALL=C sort
}
# The functions of process-reports.ex, by the same two ways.
compiled_reports() {
  elixir -pa "$1" -e 'for {name, 0} <- ProcessReports.__info__(:functions), do: IO.puts(name)' |
    grep -E '^(root_|spawned_|task$|server$|server_)' | LC_ALL=C sort
}
source_reports() {
  sed -nE 's/^  def (root_[a-z]+|spawned_[a-z]+|task|server|server_[a-z]+)(,| do).*/\1/p' "$1" | LC_ALL=C sort
}
# As the functions of a program show here.
local_functions='s|#Function<[0-9]+\.[0-9]+/([0-9]+) in [^>]*>|#Function<\1>|g'
while (( $# )); do
  name=$1 file=$2 target=$3 entry=$4
  shift 4
  echo "Checking $name ($target)" >&2
  case $mode in
    oracle)
      elixirc -o "$name" "$file"
      command="$entry()"
      case $name in
        server-supervised-wide|server-supervised-rollback|server-missing-initializer|server-initializer-errors|server-startup-exits|server-supervisor-validation|server-supervisor-defaults|server-supervisor-duplicate|server-supervisor-refusal|server-supervisor-rollback|server-supervisor-exception|exit-reasons|exit-reasons-library|exit-reasons-observed|last-conversion-watched|raised-again-actor|regex-clause|library-stack-watched|empty-stack-watched)
          # Compare monitor and link signals. OTP also logs the crash with
          # a timestamp and process ID specific to this VM.
          command="Logger.configure(level: :none); $command" ;;
      esac
      if [[ $name == module-exports-* ]]; then
        # function_exported? never autoloads a BEAM. This fresh VM must
        # load the two modules linked into the independent executable.
        command="false = function_exported?(Api, :echo, 1)
          false = function_exported?(EmptyModule, :module_info, 0)
          Code.ensure_loaded!(Api)
          Code.ensure_loaded!(EmptyModule)
          $command"
      fi
      elixir -pa "$name" -e "$command" >"$out/$name.out" 2>"$out/$name.err"
      if [[ $name == uncaught-key-* ]]; then
        # Leave out the frames of the evaluator, and the log entry of a
        # process, which has a time and a process ID.
        compiled_cases "$name" UncaughtKey | target_cases "$target" >"$out/$name.cases"
        mapfile -t functions <"$out/$name.cases"
        for function in "${functions[@]}"; do
          rc=0
          elixir -pa "$name" -e "Logger.configure(level: :none); UncaughtKey.$function()" \
            >"$out/$name-$function.out" 2>"$name.report" || rc=$?
          test "$rc" = 1
          grep -vE '^    \((elixir|stdlib) ' "$name.report" >"$out/$name-$function.err"
          # An actor program does not show the frame of this built-in yet.
          sed -i '/^    :erlang\.binary_to_integer(/d' "$out/$name-$function.err"
          if grep -q '^    Attempted function clauses' "$out/$name-$function.err"; then
            # Elixir pads the lines of this report with spaces.
            sed -i 's/ *$//' "$out/$name-$function.err"
          fi
        done
      fi
      if [[ $name == main-exits-* ]]; then
        compiled_cases "$name" MainExits | grep -vx run | LC_ALL=C sort >"$out/$name.cases"
        mapfile -t functions <"$out/$name.cases"
        for function in "${functions[@]}"; do
          rc=0
          elixir -pa "$name" -e "MainExits.$function()" \
            >"$out/$name-$function.out" 2>"$out/$name-$function.err" || rc=$?
          echo "$rc" >"$out/$name-$function.status"
        done
      fi
      if [[ $name == report-values* ]]; then
        # Elixir numbers its functions and names their place.
        sed -Ei "$local_functions" "$out/$name.out"
        for function in arguments key; do
          rc=0
          elixir -pa "$name" -e "Logger.configure(level: :none); ReportValues.crash_$function()" \
            >"$out/$name-$function.out" 2>"$name.report" || rc=$?
          test "$rc" = 1
          grep -vE '^    \((elixir|stdlib) ' "$name.report" |
            sed -E -e "$local_functions" -e 's/ *$//' >"$out/$name-$function.err"
        done
      fi
      if [[ $name == process-reports ]]; then
        # Elixir's log writes a report at some later time. This handler
        # gives each one to the main process, which then lets a last process
        # fail: the reports before that one are complete.
        cat >relay.exs <<'EX'
defmodule Relay do
  def log(event, %{config: %{owner: owner}, formatter: {module, config}}) do
    send(owner, {:report, IO.chardata_to_string(module.format(event, config))})
  end

  def print do
    receive do
      {:report, text} ->
        if not String.contains?(text, "the last report") do
          IO.write(:stderr, text)
          print()
        end
    end
  end
end

[function] = System.argv()
:ok = :logger.remove_handler(:default)
formatter = Logger.Formatter.new(format: "$message\n", colors: [enabled: false])
:ok = :logger.add_handler(:relay, Relay, %{config: %{owner: self()}, formatter: formatter})
Code.ensure_loaded!(ProcessReports)
apply(ProcessReports, String.to_existing_atom(function), [])
spawn(fn -> raise "the last report" end)
Relay.print()
EX
        compiled_reports "$name" >"$out/$name.cases"
        mapfile -t functions <"$out/$name.cases"
        for function in "${functions[@]}"; do
          rc=0
          if [[ $function == root_* ]]; then
            elixir -pa "$name" -e "ProcessReports.$function()" >"$out/$name-$function.out" 2>"$name.report" || rc=$?
            test "$rc" = 1
            sed -i '/^    (stdlib /d' "$name.report"
          else
            elixir -pa "$name" relay.exs "$function" >"$out/$name-$function.out" 2>"$name.report"
          fi
          # What an actor program does not show yet: the line that names the
          # process, the frame of a built-in with its arguments, and Task's
          # own frames and function.
          sed -E -e '/^(Process|Task) #PID<[0-9.]+> .*(raised an exception|terminating)$/d' \
            -e '/^    :erlang\.[a-z_]+\(.*\)$/d' -e '/^    \(elixir [0-9.]+\) lib\/task[./]/d' \
            -e '/^Function: /d' -e '/^    Args: /d' -e 's/^(\*\* \(ArithmeticError\) .*expression): .*/\1/' \
            -e 's/#PID<[0-9.]+>/<local PID>/' "$name.report" >"$out/$name-$function.err"
          test -s "$out/$name-$function.err"
        done
      fi
      ;;
    rust)
      if [[ $name == selected-exception-* ]]; then
        # A known exception in one branch must not legitimize a map
        # with an unknown module in another branch.
        cat >unknown-exception.ex <<'EX'
defmodule UnknownException do
  def run do
    for module <- [RuntimeError, ArgumentError] do
      :erlang.error(reason(module))
    end
  end

  defp reason(module) do
    if module == RuntimeError do
      %RuntimeError{message: "known"}
    else
      %{__struct__: module, __exception__: true, message: "unknown"}
    end
  end
end
EX
        status=0
        exn check "--$target" --entry UnknownException.run/0 unknown-exception.ex >unknown-exception.log 2>&1 || status=$?
        test "$status" = 1
        grep -F 'error[EXN-UNSUPPORTED]: this erlang.error reason may be an exception struct whose module is not known statically' unknown-exception.log
      fi
      if [[ $name == server-supervisor-restarts ]]; then
        # Only the three startup functions from the returned children may run.
        # The tuple printed before Supervisor.init is ordinary data.
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e '([.source_aliases[] | select(.role == "value")]
            | sort_by(.line, .column) | map(.receiver_argument)
            == [true, false, true, true, true, true]) and
            (.functions | has("Worker.first/1") and has("Worker.first/2") and has("Other.second/1") and
              (has("Worker.second/1") or has("Other.first/1") | not))' >/dev/null
      fi
      if [[ $name == server-supervisor-choice || $name == server-supervisor-forward ]]; then
        roles='[true, false, true]'
        if [[ $name == server-supervisor-forward ]]; then
          roles='[true, false, true, false, true, false]'
        fi
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e --argjson roles "$roles" '[.source_aliases[] | select(.role == "value")]
            | sort_by(.line, .column) | map(.receiver_argument) == $roles' >/dev/null
      fi
      if [[ $name == server-forwarded-callback ]]; then
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e '[.source_aliases[] | select(.role == "value")]
            | sort_by(.line, .column) | map(.receiver_argument)
            == [true, true, false, true, true, false, true, true, false]' >/dev/null
      fi
      if [[ $name == server-selected-callback ]]; then
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e '[.source_aliases[] | select(.role == "value")]
            | sort_by(.line, .column) | map(.receiver_argument)
            == [true, true, false, true, true, false, true, true, false]' >/dev/null
      fi
      if [[ $name == server-bound-provider ]]; then
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e '[.source_aliases[] | select(.role == "value")]
            | sort_by(.line, .column) | map(.receiver_argument)
            == [true, true, true, true, false, false, true, true, false, false, false]' >/dev/null
      fi
      if [[ $name == server-provider-choice ]]; then
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e '[.source_aliases[] | select(.role == "value")]
            | sort_by(.line, .column) | map(.receiver_argument)
            == [true, true, false, true, true, false, false]' >/dev/null
      fi
      if [[ $name == server-provider-helper ]]; then
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e '[.source_aliases[] | select(.role == "value")]
            | sort_by(.line, .column) | map(.receiver_argument)
            == [false, true, false, false, false, true, false]' >/dev/null
      fi
      if [[ $name == server-indirect-directory ]]; then
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e '[.source_aliases[] | select(.role == "value")]
            | sort_by(.line, .column) | map(.receiver_argument)
            == [false, false, false, true, false, true, false, true, false]' >/dev/null
      fi
      if [[ $name == server-recursive-directory ]]; then
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e '[.source_aliases[] | select(.role == "value")]
            | sort_by(.line, .column) | map(.receiver_argument)
            == [false, false, true, false, true, false]' >/dev/null
      fi
      if [[ $name == server-with-directory || $name == server-with-callback ]]; then
        # Both results of with can supply a directory or callback. A key,
        # startup argument or separate IO.inspect call is ordinary data.
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e --arg fixture "$name" '
            [.source_aliases[] | select(.role == "value")]
            | sort_by(.line, .column) | map(.receiver_argument)
            | if $fixture == "server-with-directory"
              then . == [false, true, true, false, true, false, true, false, true, false]
              else . == [false, true, true, false] end' >/dev/null
      fi
      if [[ $name == server-directory-fields ]]; then
        # Only the chosen fields in the pair, nested list and triple
        # reach a directory operation. Sibling aliases can be identical.
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e '[.source_aliases[] | select(.role == "value")]
            | sort_by(.line, .column) | map(.receiver_argument)
            == [false, true, true, false, true, false, false, true,
                false, true, false, false, false, true]' >/dev/null
      fi
      if [[ $name == server-callback-fields ]]; then
        # The map pattern orders the fields differently. Only the
        # selected module and the fallback are callback receivers.
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e '[.source_aliases[] | select(.role == "value")]
            | sort_by(.line, .column) | map(.receiver_argument)
            == [false, true, true, false]' >/dev/null
      fi
      if [[ $name == server-system-change-dead ]]; then
        status=0
        exn check --native --entry "$entry/0" "$file" >change-target.log 2>&1 || status=$?
        test "$status" = 1
        grep -Fx 'error[EXN-TARGET]: sys.change_code/4 requires the actor target; build with --actor' change-target.log
      fi
      if [[ $name == server-system-change-edges ]]; then
        # The argument naming a module is part of the system command.
        # gen_server dispatches to the running server's callback.
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e '
            (.adapters | has("sys.change_code/4") and has("sys.change_code/5")) and
            (.functions | has("UpgradeEdges.code_change/3")) and
            ([.source_aliases[] | select(.atom == "Elixir.WrongModule")]
              | map(.receiver_argument) == [false])' >/dev/null
      fi
      if [[ $name == server-returned-directory ]]; then
        # Only the callable directory in fixed/0 and the receiver arguments
        # passed into the two lookup paths are module references.
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e '[.source_aliases[] | select(.role == "value" and .atom == "Elixir.OwnerDirectory")]
            | sort_by(.line, .column) | map(.receiver_argument)
            == [false, true, false, false, false, false, false, true, false, true, false]' >/dev/null
      fi
      if [[ $name == server-mixed-directory || $name == server-mixed-address || $name == server-mixed-protocol || $name == server-directory-monitor ]]; then
        # A pattern and an address key use the same alias as the
        # directory. Only the actual directory argument is a receiver.
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e --arg fixture "$name" '
            [.source_aliases[] | select(.role == "value")]
            | sort_by(.line, .column) | map(.receiver_argument)
            | if $fixture == "server-mixed-directory" then . == [false, true, false]
              elif $fixture == "server-mixed-address" then . == [true]
              else . == [true, true] end' >/dev/null
      fi
      if [[ $name == server-directory-roles || $name == server-directory-choice || $name == server-directory-casts ]]; then
        # The case returns a directory. The printed alias, the key and
        # the separate tuple printed as data must remain plain values.
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e --arg fixture "$name" '
            [.source_aliases[] | select(.role == "value")]
            | sort_by(.line, .column) | map(.receiver_argument)
            | if $fixture == "server-directory-roles" then . == [false, false, false, true, true, false, false]
              elif $fixture == "server-directory-choice" then . == [true, true]
              else . == [true, true, true, true] end' >/dev/null
      fi
      if [[ $name == server-forwarded-directories ]]; then
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e '[.source_aliases[] | select(.role == "value" and (.atom == "Elixir.ForwardDirectory" or .atom == "Elixir.SecondDirectory"))]
            | sort_by(.line, .column) | map(.receiver_argument) == [false, true, true]' >/dev/null
      fi
      if [[ $name == server-supervisor-erlang ]]; then
        # In the registered form the callback is argument two. The same
        # alias inside the input tuple is plain data.
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e '[.source_aliases[] | select(.role == "value" and .atom == "Elixir.WorkerTree")]
            | sort_by(.line, .column) | map(.receiver_argument) == [true, false, true]' >/dev/null
      fi
      if [[ $name == distinct-modules-* ]]; then
        exn explain-reachability "$file" "--$target" --entry "$entry/0" |
          jq -e '.functions | has("Api.echo/1") and has(":Api.echo/1")' >/dev/null
      fi
      if [[ $name == receiver-identity-* ]]; then
        # This entry alone needs the error runtime. A rescue or even an
        # IO.inspect in the reachable code could mask missing support.
        exn emit-rust "$file" "--$target" --entry ReceiverProbe.unhandled/0 --out-dir "$name-error"
        cargo build --offline --frozen --manifest-path "$name-error/Cargo.toml"
        rc=0
        env -i PATH=/unavailable EXN_WORKER_THREADS=1 "$name-error/target/debug/exnative-application" \
          >"$name-error/stdout" 2>"$name-error/stderr" || rc=$?
        test "$rc" = 1
        test ! -s "$name-error/stdout"
        grep -Fx '** (UndefinedFunctionError) function :Api.no_echo_here/1 is undefined (module :Api is not available)' "$name-error/stderr"
        # Only the uncaught report gets a module suggestion. The ordinary
        # run entry compares the rescued Exception.message with Elixir.
        exn emit-rust "$file" "--$target" --entry ReceiverProbe.suggested/0 --out-dir "$name-hint"
        cargo build --offline --frozen --manifest-path "$name-hint/Cargo.toml"
        rc=0
        env -i PATH=/unavailable EXN_WORKER_THREADS=1 "$name-hint/target/debug/exnative-application" \
          >"$name-hint/stdout" 2>"$name-hint/stderr" || rc=$?
        test "$rc" = 1
        test ! -s "$name-hint/stdout"
        diff -u - "$name-hint/stderr" <<'BANNER'
** (UndefinedFunctionError) function :Api.echo/1 is undefined (module :Api is not available). Did you mean:

      * Api.echo/1

BANNER
      fi
      if [[ $name == process-reports ]]; then
        source_reports "$file" >"$out/$name.cases"
        mapfile -t functions <"$out/$name.cases"
        for function in "${functions[@]}"; do
          exn emit-rust "$file" "--$target" --entry "ProcessReports.$function/0" --out-dir "$name-$function"
          build_independent_program "$name-$function"
          for workers in 1 4; do
            rc=0
            env -i PATH=/unavailable EXN_WORKER_THREADS=$workers "$name-$function/target/debug/exnative-application" \
              >"$name-$function/stdout-$workers" 2>"$name-$function/stderr-$workers" || rc=$?
            if [[ $function == root_* ]]; then test "$rc" = 1; else test "$rc" = 0; fi
          done
          diff -u "$name-$function/stderr-1" "$name-$function/stderr-4"
          diff -u "$name-$function/stdout-1" "$name-$function/stdout-4"
          cp "$name-$function/stdout-1" "$out/$name-$function.out"
          if grep -F hidden-marker "$name-$function/stdout-1" "$name-$function/stderr-1"; then
            echo "the report of a process shows a hidden field" >&2
            exit 1
          fi
          if [[ $function == task ]]; then
            # The function that Task runs, where Elixir has frames of Task.
            grep -c '^    frontend/native_helpers/task\.ex:[0-9]*: anonymous fn/2 in Task\.async/1$' \
              "$name-$function/stderr-1" | grep -qx 1
          fi
          sed '/^    frontend\/native_helpers\/task\.ex:/d' "$name-$function/stderr-1" >"$out/$name-$function.err"
        done
      fi
      if [[ $name == raise-in-process ]]; then
        exn emit-rust "$file" "--$target" --entry RaiseInProcess.silent/0 --out-dir "$name-silent"
        build_independent_program "$name-silent"
        env -i PATH=/unavailable EXN_WORKER_THREADS=1 "$name-silent/target/debug/exnative-application" \
          >"$name-silent/stdout" 2>"$name-silent/stderr"
        test ! -s "$name-silent/stdout"
        line=$(grep -nF 'spawn(fn -> raise "boom" end)' "$file" | cut -d: -f1)
        printf '%s\n' '** (RuntimeError) boom' \
          "    $file:$line: anonymous fn/0 in RaiseInProcess.silent/0" |
          diff -u - "$name-silent/stderr"
      fi
      if [[ $name == raised-again || $name == raised-again-actor ]]; then
        # A cleanup wrapper must preserve the native top-level report too.
        exn emit-rust "$file" "--$target" --entry RaisedAgain.uncaught/0 --out-dir "$name-forwarded"
        build_independent_program "$name-forwarded"
        rc=0
        env -i PATH=/unavailable EXN_WORKER_THREADS=1 "$name-forwarded/target/debug/exnative-application" \
          >"$name-forwarded/stdout" 2>"$name-forwarded/stderr" || rc=$?
        test "$rc" = 1
        test ! -s "$name-forwarded/stdout"
        grep -Fx '** (FunctionClauseError) no function clause matching in RaisedAgain.only/1' "$name-forwarded/stderr"
        grep -Fx '    The following arguments were given to RaisedAgain.only/1:' "$name-forwarded/stderr"
        grep -Fx '        "text"' "$name-forwarded/stderr"
      fi
      if [[ $name == unmatched-calls-* ]]; then
        # An error that is certain to be rescued holds no report. Where a
        # `catch` can let it go, it does.
        exn emit-rust "$file" "--$target" --entry "$entry/0" --out-dir "$name-reports"
        grep -q 'ClauseReport(Box::new(' "$name-reports/src/main.rs"
        exn emit-rust "$file" "--$target" --entry UnmatchedCalls.only_rescued/0 --out-dir "$name-rescued"
        if grep 'ClauseReport(Box::new(' "$name-rescued/src/main.rs"; then
          echo "$name: a rescued error holds a report" >&2
          exit 1
        fi
      fi
      if [[ $name == uncaught-key-* ]]; then
        source_cases "$file" | target_cases "$target" >"$out/$name.cases"
        mapfile -t functions <"$out/$name.cases"
        for function in "${functions[@]}"; do
          exn emit-rust "$file" "--$target" --entry "UncaughtKey.$function/0" --out-dir "$name-$function"
          cargo build --offline --frozen --manifest-path "$name-$function/Cargo.toml"
          rc=0
          env -i PATH=/unavailable EXN_WORKER_THREADS=1 "$name-$function/target/debug/exnative-application" \
            >"$out/$name-$function.out" 2>"$name-$function/stderr" || rc=$?
          test "$rc" = 1
          skipped=0
          if [[ $function =~ ^($watching)$ ]]; then
            # The report of the process, which Elixir's side leaves to its
            # log. The function that the process runs ends with this call.
            line=$(grep -nFx '    value = Map.fetch!(map, key)' "$file" | cut -d: -f1)
            printf '%s\n' '** (KeyError) key :child not found in:' '' \
              '    %{id: 1, name: 2}' '' '    :erlang.map_get(:child, %{id: 1, name: 2})' \
              "    $file:$line: UncaughtKey.read/2" >child-report
            skipped=6
            head -n "$skipped" "$name-$function/stderr" | diff -u child-report -
          fi
          tail -n "+$((skipped + 1))" "$name-$function/stderr" >"$out/$name-$function.err"
        done
      fi
      if [[ $name == main-exits-* ]]; then
        source_cases "$file" | grep -vx run | LC_ALL=C sort >"$out/$name.cases"
        mapfile -t functions <"$out/$name.cases"
        for function in "${functions[@]}"; do
          exn emit-rust "$file" "--$target" --entry "MainExits.$function/0" --out-dir "$name-$function"
          cargo build --offline --frozen --manifest-path "$name-$function/Cargo.toml"
          rc=0
          env -i PATH=/unavailable EXN_WORKER_THREADS=1 "$name-$function/target/debug/exnative-application" \
            >"$out/$name-$function.out" 2>"$out/$name-$function.err" || rc=$?
          echo "$rc" >"$out/$name-$function.status"
        done
      fi
      if [[ $name == report-values* ]]; then
        for function in arguments key inspectors; do
          exn emit-rust "$file" "--$target" --entry "ReportValues.crash_$function/0" --out-dir "$name-$function"
          cargo build --offline --frozen --manifest-path "$name-$function/Cargo.toml"
          rc=0
          env -i PATH=/unavailable EXN_WORKER_THREADS=1 "$name-$function/target/debug/exnative-application" \
            >"$name-$function/stdout" 2>"$name-$function/stderr" || rc=$?
          test "$rc" = 1
          if grep -F sentinel "$name-$function/stderr"; then
            echo "an uncaught error shows a hidden field" >&2
            exit 1
          fi
        done
        for function in arguments key; do
          cp "$name-$function/stdout" "$out/$name-$function.out"
          cp "$name-$function/stderr" "$out/$name-$function.err"
        done
        # Elixir calls these inspectors for its report.
        test ! -s "$name-inspectors/stdout"
        head -n 1 "$name-inspectors/stderr" |
          grep -Fx '** (FunctionClauseError) no function clause matching in ReportValues.only/2'
        grep -Fx '        {#ReportValues.Loud<...>, #ReportValues.Failing<...>, %Time{hour: 99, minute: 2, second: 3, microsecond: {0, 0}, calendar: Calendar.ISO}, #Stream<...>}' \
          "$name-inspectors/stderr"
      fi
      if [[ $name == inspect-derived-* ]]; then
        # The report of an uncaught error shows the public fields only.
        exn emit-rust "$file" "--$target" --entry InspectDerived.crash/0 --out-dir "$name-crash"
        cargo build --offline --frozen --manifest-path "$name-crash/Cargo.toml"
        rc=0
        env -i PATH=/unavailable EXN_WORKER_THREADS=1 "$name-crash/target/debug/exnative-application" \
          >"$name-crash/stdout" 2>"$name-crash/stderr" || rc=$?
        test "$rc" = 1
        test ! -s "$name-crash/stdout"
        grep -Fx '** (MatchError) no match of right hand side value:' "$name-crash/stderr"
        grep -F '#InspectDerived.Account<email: "a@example.org", ok?: true, ...>' "$name-crash/stderr"
        grep -F '#InspectDerived.Both<b: "visible", ...>' "$name-crash/stderr"
        if grep -F hidden-marker "$name-crash/stderr"; then
          echo "an uncaught error shows a hidden field" >&2
          exit 1
        fi
        # An option that is not understood could hide a field.
        cat >misspelled-field.ex <<'EX'
defmodule Misspelled do
  @derive {Inspect, except: [:passwrod]}
  defstruct password: "x"
  def run, do: IO.inspect(%Misspelled{})
end
EX
        cat >misspelled-option.ex <<'EX'
defmodule Misspelled do
  @derive {Inspect, excpet: [:password]}
  defstruct password: "x"
  def run, do: IO.inspect(%Misspelled{})
end
EX
        cat >misspelled-value.ex <<'EX'
defmodule Misspelled do
  @derive {Inspect, only: nil}
  defstruct password: "x"
  def run, do: IO.inspect(%Misspelled{})
end
EX
        for part in field option value; do
          status=0
          exn check "--$target" --entry Misspelled.run/0 "misspelled-$part.ex" >misspelled.log 2>&1 || status=$?
          test "$status" = 1
          grep -F ' of a derived Inspect' misspelled.log
        done
      fi
      if [[ $name == server-async-via ]]; then
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e '[.source_aliases[] | select(.atom == "Elixir.AsyncDirectory" and .role == "value")]
            | sort_by(.line, .column) | map(.receiver_argument) == [true, true, true, true, false]' >/dev/null
      fi
      if [[ $name == server-named ]]; then
        # A saved key, an inline option and an Erlang registration all
        # identify the same module as the directory.
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e '[.source_aliases[] | select(.atom == "Elixir.Registry" and .role == "value")]
            | sort_by(.line, .column) | map(.receiver_argument) == [true, true, true]' >/dev/null
      fi
      if [[ $name == server-saved-directory ]]; then
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e '[.source_aliases[] | select(.atom == "Elixir.SavedDirectory" and .role == "value")]
            | sort_by(.line, .column) | map(.receiver_argument) == [true, true, false]' >/dev/null
      fi
      if [[ $name == server-via ]]; then
        # Direct directory, forwarded directory and the same module as data.
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e '[.source_aliases[] | select(.atom == "Elixir.PidDirectory" and .role == "value")]
            | sort_by(.line, .column) | map(.receiver_argument) == [true, true, false, true]' >/dev/null
        cat >own-lookup.ex <<'EX'
defmodule GenServer do
  def whereis({:via, directory, key}), do: {directory, key}
end
defmodule OwnLookup do
  def run, do: IO.inspect(GenServer.whereis({:via, MyDirectory, MyKey}))
end
EX
        exn explain-reachability own-lookup.ex --actor --entry OwnLookup.run/0 |
          jq -e '[.source_aliases[] | select(.role == "value")]
            | map(.receiver_argument) == [false, false]' >/dev/null
      fi
      if [[ $name == server-supervised-targets ]]; then
        # The same atom can select an actual start function, appear in an
        # unused callback and occur as a value in an ordinary data tuple.
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e '[.source_aliases[] | select(.atom == "Elixir.AlternativeStart" and .role == "value")]
            | sort_by(.line, .column) | map(.receiver_argument) == [true, false, false]' >/dev/null
      fi
      if [[ $name == server-supervised-clauses ]]; then
        # Change only the second clause. Inspecting the first map alone
        # would silently plan the wrong function or admit an invalid policy.
        if exn check --actor --entry "$entry/0" wrong-start.ex >wrong-start.log 2>&1; then
          echo "accepted an undefined startup function" >&2
          exit 1
        fi
        grep -F 'child startup requires a reachable public function' wrong-start.log
        if exn check --actor --entry "$entry/0" wrong-id.ex >wrong-id.log 2>&1; then
          echo "accepted inconsistent child identities" >&2
          exit 1
        fi
        grep -F 'child_spec/1 branches must agree' wrong-id.log
        if exn check --actor --entry "$entry/0" wrong-policy.ex >wrong-policy.log 2>&1; then
          echo "accepted an invalid restart policy" >&2
          exit 1
        fi
        grep -F 'unsupported child restart policy' wrong-policy.log
        # OTP accepts this value at startup but exits with timeout_value
        # while shutting down. Never turn that exit into a long timer or
        # move the error to policy evaluation before the child even starts.
        exn check --actor --entry "$entry/0" last-delay.ex
        exn check --actor --entry "$entry/0" wide-delay.ex
        if exn check --actor --entry "$entry/0" negative-delay.ex >negative-delay.log 2>&1; then
          echo "accepted a negative shutdown wait" >&2
          exit 1
        fi
        grep -F "unsupported child shutdown policy" negative-delay.log
        if exn check --actor --entry "$entry/0" implicit-delay.ex >implicit-delay.log 2>&1; then
          echo "accepted differing defaults without selecting the child type" >&2
          exit 1
        fi
        grep -F 'a varying child policy must be explicit' implicit-delay.log
      fi
      if [[ $name == server-supervised-bound || $name == server-supervised-forward ]]; then
        # Check both uses of the same source atom, including the explicit
        # startup tuple and a helper that reorders receiver and data.
        roles="[false, true, false, true]"
        atom=Elixir.BoundChild
        if [[ $name == server-supervised-forward ]]; then
          roles="[false, false, true]"
          atom=Elixir.ExplicitChild
        fi
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e --arg atom "$atom" --argjson roles "$roles" '[.source_aliases[] |
            select(.atom == $atom and .role == "value")] | sort_by(.line, .column) |
            map(.receiver_argument) == $roles' >/dev/null
      fi
      if [[ $name == server-forwarded-children ]]; then
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e '[.source_aliases[] | select(.role == "value" and
            (.atom == "Elixir.SupWorker" or .atom == "Elixir.SupIgnored"))]
            | sort_by(.line, .column) | map(.receiver_argument) ==
              [false, true, true, false]' >/dev/null
      fi
      if [[ $name == server-forwarded-start ]]; then
        # The same atom names a process, supplies initial state and selects
        # a callback. Only the two callback sites are module arguments.
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e '[.source_aliases[] | select(.atom == "Elixir.Callback" and .role == "value")]
            | sort_by(.line, .column) | map(.receiver_argument) ==
              [false, true, false, true, false, false]' >/dev/null
      fi
      if [[ $name == server-supervisor-init ]]; then
        # The tree name appears once as ordinary data and twice as the
        # callback module. Registration can prevent the second invocation.
        exn explain-reachability "$file" --actor --entry "$entry/0" |
          jq -e '[.source_aliases[] | select(.role == "value" and .atom == "Elixir.Tree")]
            | sort_by(.line, .column) | map(.receiver_argument) == [false, true, true]' >/dev/null
        # Leave the overload in place, removing only the one-argument target.
        if exn check --actor --entry "$entry/0" missing-arity.ex >missing-arity.log 2>&1; then
          echo "accepted a startup function at the wrong arity" >&2
          exit 1
        fi
        grep -F 'missing public child start Service.start_link/1' missing-arity.log
      fi
      exn emit-rust "$file" "--$target" --entry "$entry/0" --out-dir "$name"
      jq -e '.original == {} and .original_macro_expansions == {} and
        .unmeasured_macro_functions == []' "$name/reachability.json" >/dev/null
      if [[ $name == bound-device-replies ]]; then
        # Keep the bound rescue distinct from the raw catch control.
        jq -e '(.functions | has("IO.binwrite/2") and has("ExNative.Native.IoRequest.request/2")) and
          (.capabilities | has("rescue-erlang-error") and (has("catch-error") | not))' "$name/reachability.json" >/dev/null
      fi
      if [[ $name == reraise-* ]]; then
        # An arbitrary list or an earlier rescue's stack may have the
        # right layout. Neither denotes the current caught failure.
        for entrypoint in stale fabricated; do
          if exn check "$file" "--$target" --entry "NotCurrent.$entrypoint/0" >trace.log 2>&1; then
            echo "accepted $entrypoint reraise stack on $target" >&2
            exit 1
          fi
          grep -F 'error[EXN-UNSUPPORTED]: erlang.raise/3 requires the current caught stacktrace' trace.log
        done
        # Two calls pass equal aliases as the owner and as data. No
        # other value alias, including a struct field, selects a module.
        exn explain-reachability "$file" "--$target" --entry "$entry/0" |
          jq -e '
            [.source_aliases[] | select(.role == "value" and
              (.atom == "Elixir.ArgumentError" or .atom == "Elixir.RuntimeError"))]
            | group_by(.line, .atom)
            | map(sort_by(.column))
            | (map(select(length == 2) | map(.receiver_argument)) == [[true, false], [true, false]])
              and (map(.[] | select(.receiver_argument) | .atom) == ["Elixir.ArgumentError", "Elixir.RuntimeError"])' >/dev/null
      fi
      if [[ $name == table-existence ]]; then
        # Whoever reads the list, or can fail with it, is still refused.
        for entrypoint in printed matched guarded; do
          if exn check "$file" "--$target" --entry "TableMetadata.$entrypoint/0" >metadata.log 2>&1; then
            echo "accepted ets.info/1 where its list is observed: $entrypoint" >&2
            exit 1
          fi
          grep -F 'error[EXN-CALL]: no native definition or adapter for ets.info/1' metadata.log
        done
        # A name for the list reads it, and without a clause for the list
        # the CaseClauseError would hold it.
        cat >table-list.ex <<'EX'
defmodule TableList do
  def bound do
    case :ets.info(:exn_open) do
      :undefined -> 0
      list -> length(list)
    end
  end

  def unmatched do
    case :ets.info(:exn_open) do
      :undefined -> 0
    end
  end
end
EX
        for entrypoint in bound unmatched; do
          if EXN_ALLOW_MISSING_ELSE=1 exn check table-list.ex "--$target" --entry "TableList.$entrypoint/0" >metadata.log 2>&1; then
            echo "accepted ets.info/1 where its list is observed: $entrypoint" >&2
            exit 1
          fi
          grep -F 'error[EXN-CALL]: no native definition or adapter for ets.info/1' metadata.log
        done
      fi
      if [[ $name == recursive-catch-* ]]; then
        # A catch-all in inner/1 consumes its throw. A guarded clause in
        # guarded/1 can still pass an unmatched throw to partial/1.
        jq -e '.functions | has("RecursiveCatch.inner/1") and
          has("RecursiveCatch.guarded/1") and has("RecursiveCatch.nest/2") and
          has("RecursiveCatch.absorb/0") and has("RecursiveCatch.nested_list/1") and
          (has("RecursiveCatch.unreachable/1") | not)' "$name/reachability.json" >/dev/null
      fi
      build_independent_program "$name"
      executable="$PWD/$name/target/debug/exnative-application"
      workers=(1)
      if [[ $target == actor ]]; then
        workers+=(2 4)
      fi
      for count in "${workers[@]}"; do
        # Each worker count gets a fresh directory, including input files.
        run="$PWD/$name/run-$count"
        mkdir "$run"
        (cd "$run" && env -i PATH=/unavailable EXN_WORKER_THREADS="$count" "$executable") \
          >"$run/stdout" 2>"$run/stderr"
        if [[ $count == 1 ]]; then
          cp "$run/stdout" "$out/$name.out"
          cp "$run/stderr" "$out/$name.err"
          if [[ $name == exit-reasons ]]; then
            # Elixir leaves the reports to its log, which is off. Of the 34
            # processes six exit on purpose.
            test "$(grep -c '^\*\* (ArgumentError) ' "$run/stderr")" = 28
            : >"$out/$name.err"
          fi
          if [[ $name == empty-stack-watched ]]; then
            test "$(grep -c '^\*\* (Enum.EmptyError) ' "$run/stderr")" = 12
            : >"$out/$name.err"
          fi
          if [[ $name == library-stack-watched ]]; then
            test "$(grep -c '^\*\* (' "$run/stderr")" = 8
            # Four Enum calls, including a tail call and a reraise. The
            # other two library failures come from String and Integer.
            test "$(grep -Fxc '    (elixir 1.20.5) lib/enum.ex:1926: anonymous fn/0 in Enum.max/1' "$run/stderr")" = 4
            grep -Fx '    (elixir 1.20.5) lib/string.ex:1137: String.replace_leading/3' "$run/stderr"
            grep -Fx '    (elixir 1.20.5) lib/string.ex:1433: String.trim/2' "$run/stderr"
            grep -Fx '    (elixir 1.20.5) lib/integer.ex:355: Integer.parse/2' "$run/stderr"
            test "$(grep -Fc '    (elixir 1.20.5) lib/' "$run/stderr")" = 7
            : >"$out/$name.err"
          fi
          if [[ $name == raised-again-actor ]]; then
            test "$(grep -c '^\*\* (' "$run/stderr")" = 8
            grep -Fx '** (UndefinedFunctionError) function ChangedReason.crash/1 is undefined or private' "$run/stderr"
            grep -Fx '** (FunctionClauseError) no function clause matching in ChangedReason.crash/1' "$run/stderr"
            grep -Fx '** (ArgumentError) argument error' "$run/stderr"
            grep -Fx '** (ErlangError) Erlang error: :plain' "$run/stderr"
            grep -Fx '** (FunctionClauseError) no function clause matching in RaisedAgain.only/1' "$run/stderr"
            grep -F 'RaisedAgain.only("text")' "$run/stderr"
            grep -Fx '** (ErlangError) Erlang error: {:refused, [1, 2]}' "$run/stderr"
            grep -Fx '** (throw) :thrown' "$run/stderr"
            grep -Fx '** (ErlangError) Erlang error: :number' "$run/stderr"
            : >"$out/$name.err"
          fi
          if [[ $name == regex-clause ]]; then
            test "$(grep -c '^\*\* (FunctionClauseError) ' "$run/stderr")" = 3
            : >"$out/$name.err"
          fi
          if [[ $name == last-conversion-watched ]]; then
            test "$(grep -c '^\*\* (ArgumentError) ' "$run/stderr")" = 6
            : >"$out/$name.err"
          fi
          if [[ $name == exit-reasons-library || $name == exit-reasons-observed ]]; then
            # Six of its twenty processes fail in Enum.
            test "$(grep -c '^\*\* (ArgumentError) ' "$run/stderr")" = 14
            test "$(grep -c '^\*\* (Enum.EmptyError) ' "$run/stderr")" = 6
            : >"$out/$name.err"
          fi
        else
          diff -u "$out/$name.out" "$run/stdout"
          diff -u "$PWD/$name/run-1/stderr" "$run/stderr"
        fi
      done
      ;;
    *) exit 2 ;;
  esac
  test -s "$out/$name.out"
done
