#!/usr/bin/env bash
set -uo pipefail

fail() {
    printf 'ExNative host check failed: %s\n' "$*" >&2
    exit 1
}

if [[ ${1-} != --isolated ]]; then
    scratch=$(mktemp -d -t exnative-build-check-XXXXXXXX) || exit
    cleanup() {
        local status=$?
        trap - EXIT
        if [[ -s $scratch/command-seconds ]]; then
            printf 'Host check command wall times, in seconds:\n' >&2
            cat -- "$scratch/command-seconds" >&2
        fi
        rm -rf -- "$scratch"
        exit "$status"
    }
    trap cleanup EXIT
    mkdir -m 700 -- "$scratch"/{bin,work,tmp,home,config,data,state,cache,runtime} || exit
    env -i -C "$scratch/work" PATH="$scratch/bin:$PATH" LANG=C.UTF-8 ERL_FLAGS='+S 2:2' \
        TMPDIR="$scratch/tmp" HOME="$scratch/home" XDG_CONFIG_HOME="$scratch/config" \
        XDG_DATA_HOME="$scratch/data" XDG_STATE_HOME="$scratch/state" \
        XDG_CACHE_HOME="$scratch/cache" XDG_RUNTIME_DIR="$scratch/runtime" \
        EXN_PROGRESS_LIMIT="${EXN_PROGRESS_LIMIT:?}" EXN_CLI_HELPERS="${EXN_CLI_HELPERS:?}" \
        bash "$(realpath "$0")" --isolated "$scratch" "$@"
    exit $?
fi
shift
scratch=$1
distribution=$2
fixture=$3
ffi_source=$4
ffi_fixture=$5
shared_source=$6
shared_libraries=$7
actor_source=$8
gnu_loader=$9
gnu_library_path=${10}
stdout=$scratch/stdout
stderr=$scratch/stderr
expected=$scratch/expected

# A command runs under tests/progress-limit.sh instead of a deadline: many
# build release and actor programs, which takes minutes on a busy host. It
# ends after 60 s in which it and every process it started used no CPU, or
# at a backstop of 20 minutes, either way with a report of its processes.
# Each command's wall time is reported at the end, which shows the
# backstop's margin. EXN_PROGRESS_LIMIT and EXN_CLI_HELPERS name
# tests/progress-limit.sh and tests/cli-helpers.sh.
run() {
    local want=$1 status=0 start=$SECONDS label
    shift
    label=$*
    bash "${EXN_PROGRESS_LIMIT:?}" "${EXN_CLI_HELPERS:?}" 60 20m "$@" >"$stdout" 2>"$stderr" || status=$?
    printf '%s\t%s\n' "$((SECONDS - start))" "${label//$'\n'/ }" >> "$scratch/command-seconds" ||
        fail 'could not record a wall time'
    if [[ $status != "$want" ]]; then
        cat "$stdout" "$stderr" >&2
        fail "expected exit $want, got $status from $*"
    fi
}

output() {
    printf '%s' "$1" >"$expected"
    cmp -s "$stdout" "$expected" || {
        diff -u "$expected" "$stdout" >&2
        fail 'unexpected stdout'
    }
}

contains() {
    grep -Fq -- "$2" "$1" || { cat "$1" >&2; fail "missing $2"; }
}

graph() {
    jq -e "$1" "$2" >/dev/null || { cat "$2" >&2; fail 'unexpected JSON'; }
}

standalone() {
    run 0 nix-store -q --references "$1"
    [[ ! -s $stdout ]] || fail "store references in $1"
}

isolated() {
    run 0 bwrap --unshare-all --die-with-parent --ro-bind "$1" "$2" \
        --clearenv --setenv PATH /unavailable "$2"
    [[ ! -s $stderr ]] || fail "stderr from isolated $2"
}

# Starts a program that is built already (a run's executable is cached
# first), so its deadline for the first line is many times its start.
application_threads() {
    local wanted=$1 wrapper=$2
    shift 2
    local child pid threads ready deadline=$((SECONDS + 120))
    : >"$stdout"
    "$@" >"$stdout" 2>"$stderr" &
    pid=$!
    while [[ ! -s $stdout && -d /proc/$pid && $SECONDS -lt $deadline ]]; do
        sleep .025
    done
    if ! IFS= read -r ready <"$stdout" || [[ $ready != '--workers|42' ]]; then
        cat "$stdout" "$stderr" >&2
        fail "worker fixture failed to start: $*"
    fi
    child=$pid
    if [[ $wrapper == yes ]]; then
        # The compiler forks the application from the thread that runs the
        # command, and /proc lists each thread's children separately.
        local task found children=()
        for task in "/proc/$pid/task/"*/children; do
            read -r -a found <"$task" || true
            children+=("${found[@]}")
        done
        [[ ${#children[@]} == 1 && ${children[0]} =~ ^[0-9]+$ ]] || fail "expected one application child of $pid"
        child=${children[0]}
    fi
    threads=$(awk '$1 == "Threads:" { print $2 }' "/proc/$child/status") || fail 'could not count application threads'
    [[ $threads == "$wanted" ]] || fail "expected $wanted application threads, saw $threads"
    binary=$(readlink "/proc/$child/exe") || fail 'could not identify application executable'
    wait "$pid" || { cat "$stderr" >&2; fail "worker fixture failed: $*"; }
}

# The exported archive contains a regular executable and no other files.
[[ $(tar -tvf "$distribution/exn.tar") == -*' exn' &&
    $(tar -tf "$distribution/exn.tar") == exn ]] || fail 'unexpected archive members'
tar -xf "$distribution/exn.tar" -C "$scratch/bin" -- exn || fail 'could not unpack compiler'
compiler=$scratch/bin/exn
packaged=$distribution/compiler/bin/exn
[[ -f $compiler && ! -L $compiler && -f $packaged && ! -L $packaged ]] || fail 'compiler must be a regular file'
[[ $(od -An -tx1 -N4 "$compiler") == ' 7f 45 4c 46' ]] || fail 'compiler is not an ELF file'
cmp -s "$compiler" "$packaged" || fail 'the archive and package differ'
ln -s -- "$fixture" hello.ex || fail 'could not link hello fixture'

run 0 exn --about
[[ $(<"$stdout") == *'PF=linux-amd64 VARIANT=musl' ]] || fail 'unexpected build identity'

# The packaged compiler must compile source without an oracle. An explicit
# comparison can use the pinned Elixir supplied by this test.
run 0 env EXN_ELIXIR=/unavailable EXN_FRONTEND=/unavailable EXN_PARSER=/unavailable exn check hello.ex --native
run 2 env EXN_ELIXIR=/unavailable exn parse hello.ex --compare
contains "$stderr" "could not run /unavailable"
run 0 env EXN_ELIXIR=/unavailable exn parse hello.ex --compare --elixir "$(command -v elixir)"
[[ ! -e $distribution/exn-parse ]] || fail 'the package still ships exn-parse'
run 0 exn parse hello.ex --compare --tokens
contains "$stdout" 'hello.ex: the parser matches Elixir '

# /dev/full deterministically reproduces ENOSPC without filling the filesystem.
# A diagnostic write failure must preserve the invocation error, not SIGABRT.
for format in human json; do
    run 2 bash -c 'exec "$@" 2>/dev/full' bash exn --invalid --diagnostics "$format"
done

cat >arguments.ex <<'ELIXIR'
defmodule Arguments do
  def main, do: IO.puts(Enum.join(System.argv(), "|"))

  def wait do
    main()
    receive do
    after
      1500 -> :ok
    end
  end
end
ELIXIR
app_args=(--actor --target actor 'a b' '' café -- --release)
args_output=$'--actor|--target|actor|a b||café|--|--release\n'
before=$(ls -A)
run 0 elixir -r arguments.ex -e 'Arguments.main()' -- "${app_args[@]}"
output "$args_output"
run 0 exn run arguments.ex --entry Arguments.main/0 --native --release -- "${app_args[@]}"
output "$args_output"
run 0 elixir -r arguments.ex -e 'Arguments.main()' --
output $'\n'
run 0 exn run arguments.ex --entry Arguments.main/0 --native --release --
output $'\n'
[[ $(ls -A) == "$before" ]] || fail 'run left output in the working directory'
run 0 exn build arguments.ex --platform wasm32-wasip1 --native --release --out 'arguments wasi.wasm'
run 0 wasmtime run 'arguments wasi.wasm' "${app_args[@]}"
output "$args_output"
run 2 exn build arguments.ex --platform wasm32-wasip1 --actor --out unsupported.wasm
contains "$stderr" 'wasm32-wasip1 requires --native'
[[ ! -e unsupported.wasm ]] || fail 'unsupported actor target left output'
run 2 exn run arguments.ex --platform wasm32-wasip1 --native
contains "$stderr" 'unexpected or repeated argument --platform'
run 2 exn build arguments.ex --platform wasm32-wasip1 --native --small
contains "$stderr" 'wasm32-wasip1 requires the release or debug profile'
run 1 exn check "$ffi_source" --platform wasm32-wasip1 --native
contains "$stderr" 'C FFI requires a host application target'
for profile in --release --fast; do
    run 0 exn run arguments.ex --entry Arguments.main/0 --actor "$profile" -- "${app_args[@]}"
    output "$args_output"
done

cat >entry-script.exs <<'ELIXIR'
defmodule EntryScript do
  def main, do: IO.puts("alternate entry")
  def start, do: IO.puts(Enum.join(System.argv(), "|"))
end

EntryScript.start()
ELIXIR
run 0 elixir entry-script.exs 'two words' café
output $'two words|café\n'
run 0 exn run entry-script.exs --native --release -- 'two words' café
output $'two words|café\n'
if grep -Fq '[EXN-FRONTEND-OUTPUT]' "$stderr"; then fail 'script entry ran during compilation'; fi
run 0 exn run entry-script.exs --entry EntryScript.main/0 --native --release -- 'two words' café
output $'alternate entry\n'
if grep -Fq '[EXN-FRONTEND-OUTPUT]' "$stderr"; then fail 'explicit entry allowed script compile-time output'; fi
cp entry-script.exs entry-script.exn || fail 'could not prepare .exn fixture'
run 0 exn run entry-script.exn --native --release -- 'two words' café
output $'alternate entry\n'
if grep -Fq '[EXN-FRONTEND-OUTPUT]' "$stderr"; then fail '.exn entry ran during compilation'; fi

cp entry-script.exs entry-script.ex || fail 'could not prepare .ex fixture'
run 0 exn run entry-script.ex --native --release -- 'two words' café
output $'two words|café\n'
cat >tagged.exn <<'ELIXIR'
defmodule TaggedEntry do
  def main, do: IO.puts("main entry")
  @entry
  def start, do: IO.puts("tagged entry")
end
IO.puts("script entry")
ELIXIR
run 0 exn run tagged.exn --native --release
output $'tagged entry\n'
run 0 exn run tagged.exn --entry TaggedEntry.main/0 --native --release
output $'main entry\n'
cat >tagged-default.exn <<'ELIXIR'
defmodule TaggedDefault do
  @entry
  def start(message \\ "guarded default entry") when is_binary(message), do: IO.puts(message)
end
ELIXIR
run 0 exn run tagged-default.exn --native --release
output $'guarded default entry\n'
cat >tagged-nested.exn <<'ELIXIR'
defmodule TaggedContainer do
  defmodule Inner do
    @entry
    def start, do: IO.puts("nested entry")
  end
end
ELIXIR
run 0 exn run tagged-nested.exn --native --release
output $'nested entry\n'
cat >statements.exn <<'ELIXIR'
defmodule ScriptHelper do
  def start, do: IO.puts("helper")
end
ScriptHelper.start()
IO.puts(Enum.join(System.argv(), "|"))
ELIXIR
run 0 elixir statements.exn café 'two words'
cp "$stdout" "$expected" || exit
run 0 exn run statements.exn --native --release -- café 'two words'
cmp -s "$stdout" "$expected" || fail 'top-level statement output differs'
cat >invalid-entry.exn <<'ELIXIR'
defmodule InvalidEntry do
  @entry
  def start(argument), do: argument
end
ELIXIR
run 1 exn check invalid-entry.exn --native
grep -Fq '@entry must immediately precede a public zero-arity function' "$stderr" || fail 'missing invalid entry diagnostic'

cat >statement-order.ex <<'ELIXIR'
message = "after"
IO.puts("before")
defmodule FirstStatementModule do
  def main, do: IO.puts("not the script entry")
end
IO.puts("between")
defmodule LastStatementModule do
  def start, do: IO.puts("module call")
end
LastStatementModule.start()
IO.puts(message)
ELIXIR
run 0 elixir statement-order.ex
cp "$stdout" "$expected" || exit
run 0 exn run statement-order.ex --native --release
cmp -s "$stdout" "$expected" || fail 'statements outside modules changed order'
cat >forward-entry.exn <<'ELIXIR'
ForwardEntry.start()
defmodule ForwardEntry do
  def start, do: IO.puts("forward entry")
end
ELIXIR
run 0 exn run forward-entry.exn --native --release
output $'forward entry\n'

worker_args=(arguments.ex --entry Arguments.wait/0 --actor --release)
run 0 exn build "${worker_args[@]}" --workers 3 --out 'argument workers'
direct=(./'argument workers' --workers 42)
application_threads 4 no env -u ERL_FLAGS "${direct[@]}"
application_threads 3 no env -u ERL_FLAGS TOKIO_WORKER_THREADS=2 "${direct[@]}"
application_threads 5 no env 'ERL_FLAGS=+S "7:4" -extra +S 1' TOKIO_WORKER_THREADS=2 "${direct[@]}"
application_threads 6 no env ERL_FLAGS='+S 7:4' TOKIO_WORKER_THREADS=2 EXN_WORKER_THREADS=5 "${direct[@]}"
# Build and cache the run's executable under run's limits, so that the same
# run below, which waits for the program's first line, builds nothing.
run 0 env TOKIO_WORKER_THREADS=2 EXN_WORKER_THREADS=5 exn run "${worker_args[@]}" -- --workers 42
output $'--workers|42\n'
application_threads 6 yes env TOKIO_WORKER_THREADS=2 EXN_WORKER_THREADS=5 \
    "$compiler" run "${worker_args[@]}" -- --workers 42
cached=$binary
application_threads 1 yes env TOKIO_WORKER_THREADS=2 EXN_WORKER_THREADS=5 \
    "$compiler" run "${worker_args[@]}" --workers 1 -- --workers 42
[[ $cached == "$binary" ]] || fail 'run worker override changed the cached executable'
run 1 env EXN_WORKER_THREADS=0 "${direct[@]}"
contains "$stderr" 'EXN_WORKER_THREADS requires a positive integer'
run 2 exn run "${worker_args[@]}" --workers 0
contains "$stderr" '--workers requires a positive integer'
run 2 exn run arguments.ex --entry Arguments.main/0 --native --workers 2
contains "$stderr" '--workers requires the actor target'
run 2 exn check arguments.ex --entry Arguments.wait/0 --actor --workers 2
contains "$stderr" 'unexpected or repeated argument --workers'

run 0 elixir -r hello.ex -e 'Hello.main()'
output $'hello world\n'
run 0 exn run hello.ex --entry Hello.main/0 --target actor --release
output $'hello world\n'
run 0 exn explain-reachability hello.ex --entry Hello.main/0 --actor
graph '.dependencies == ["tokio"] and .capabilities.actors == ["Hello.main/0", "actors"]' "$stdout"
cat >actors.ex <<'ELIXIR'
defmodule Actors do
  def main, do: Process.monitor(self(), alias: :explicit_unalias)
  def time_offset, do: :erlang.monitor(:time_offset, :clock_service, [])
  def spawn_options, do: :erlang.spawn_opt(fn -> :ok end, [])
  def remote_spawn_options, do: :erlang.spawn_opt(:native_remote, fn -> :ok end, [])
end
ELIXIR
run 0 exn check actors.ex --entry Actors.main/0 --actor --diagnostics json
run 1 exn check actors.ex --entry Actors.time_offset/0 --actor --diagnostics json
graph '.code == "EXN-ACTOR-UNSUPPORTED" and .message == "monitor kind must be :process" and .path[-1] == "Actors.time_offset/0"' "$stderr"
run 0 exn check actors.ex --entry Actors.spawn_options/0 --actor --diagnostics json
run 1 exn check actors.ex --entry Actors.remote_spawn_options/0 --actor --diagnostics json
graph '.code == "EXN-ACTOR-UNSUPPORTED" and .path[-1] == "actors"' "$stderr"
run 2 exn check hello.ex --entry Hello.main/0 --native --actor --diagnostics json
graph '.code == "EXN-INVOCATION"' "$stderr"

cat >arithmetic.ex <<'ELIXIR'
defmodule Arithmetic do
  def main, do: IO.puts(add(9223372036854775807, 1))
  defp add(a, b), do: a + b
end
ELIXIR
run 0 exn run arithmetic.ex --entry Arithmetic.main/0 --native --release
output $'9223372036854775808\n'
run 0 exn build arithmetic.ex --entry Arithmetic.main/0 --native --fast --out fast
accelerated=$(realpath -e fast) || fail 'missing fast executable'
standalone "$accelerated"
isolated "$accelerated" /fast
output $'9223372036854775808\n'

cat >map.ex <<'ELIXIR'
defmodule MapBuild do
  IO.puts("compiling MapBuild")

  def main do
    [argument] = System.argv()
    value = String.to_integer(argument)
    map = Map.put(%{key: 1}, :key, value)
    IO.puts(Map.get(map, :key, 0))
  end
end
ELIXIR
run 0 exn build map.ex --entry MapBuild.main/0 --native --small --out 'small map' --print-reachability
contains "$stderr" 'compiling MapBuild'
graph '.entry == "MapBuild.main/0" and (.dependencies | index("dlmalloc") != null)' "$stdout"
small_map=$(realpath -e 'small map') || fail 'missing map executable'
standalone "$small_map"
run 0 "$small_map" 9223372036854775808
output $'9223372036854775808\n'
[[ ! -s $stderr ]] || fail 'small map wrote to stderr'

cat >join.ex <<'ELIXIR'
defmodule JoinBuild do
  def main do
    IO.puts(Enum.map(System.argv(), &String.duplicate(&1, 2)) |> Enum.join())
  end
end
ELIXIR
run 0 exn build join.ex --entry JoinBuild.main/0 --native --small --out 'small join'
small_join=$(realpath -e 'small join') || fail 'missing join executable'
standalone "$small_join"
run 0 "$small_join"
output $'\n'
[[ ! -s $stderr ]] || fail 'small join wrote to stderr'
run 0 "$small_join" é 🍊
output $'éé🍊🍊\n'
[[ ! -s $stderr ]] || fail 'small join wrote to stderr'

cat >arithmetic-error.ex <<'ELIXIR'
defmodule ArithmeticErrorCase do
  def main, do: IO.puts(quotient(1, 0))
  defp quotient(a, b), do: div(a, b)
end
ELIXIR
arithmetic_error=(arithmetic-error.ex --entry ArithmeticErrorCase.main/0)
for profile in --release --small --fast; do
    run 1 exn run "${arithmetic_error[@]}" --native "$profile"
    [[ ! -s $stdout ]] || fail 'error unexpectedly wrote to stdout'
    contains "$stderr" '(ArithmeticError)'
done
run 1 exn run "${arithmetic_error[@]}" --actor --release
[[ ! -s $stdout ]] || fail 'actor error unexpectedly wrote to stdout'
contains "$stderr" '(ArithmeticError)'

hello=(build hello.ex --entry Hello.main/0 --target native)
run 0 exn "${hello[@]}" --release --out 'hello release'
[[ ! -s $stdout ]] || fail 'build unexpectedly wrote to stdout'
run 0 exn "${hello[@]}" --small --out 'hello small'
run 0 exn "${hello[@]}" --debug
release_size=$(stat -Lc %s 'hello release') || fail 'missing release size'
small_size=$(stat -Lc %s 'hello small') || fail 'missing small size'
(( 2 * small_size < release_size )) || fail 'small profile exceeded its size budget'
for name in 'hello release' 'hello small' hello; do
    [[ -L $name ]] || fail "expected output link $name"
    executable=$(realpath -e "$name") || fail "missing executable $name"
    standalone "$executable"
    run 0 readelf -SW "$executable"
    if [[ $name == hello ]]; then
        contains "$stdout" .debug_info
    elif grep -Fq .debug_info "$stdout"; then
        fail "$name includes debug information"
    fi
    isolated "$executable" /hello
    output $'hello world\n'
done
# A script's interpreter is absent in the empty root.
printf '#!/missing/interpreter\nexit 0\n' >"$scratch/script"
run 0 install -m 755 "$scratch/script" "$scratch/interpreted"
run 1 bwrap --unshare-all --die-with-parent --ro-bind "$scratch/interpreted" /interpreted /interpreted
contains "$stderr" execvp
contains "$stderr" 'No such file or directory'

run 0 exn build "$actor_source" --entry ExNativeActorLifecycle.main/0 --actor --release --out 'actor release'
actor=$(realpath -e 'actor release') || fail 'missing actor executable'
standalone "$actor"
actor_output=$'worker ready\nhellohello\nworker stopped\n'
run 0 elixir -r "$actor_source" -e 'ExNativeActorLifecycle.main()'
output "$actor_output"
[[ ! -s $stderr ]] || fail 'actor reference wrote to stderr'
isolated "$actor" /actor
output "$actor_output"

printf 'retain me' >existing
run 1 exn "${hello[@]}" --out existing --diagnostics json
graph '.code == "EXN-BUILD" and (.message | contains("already exists"))' "$stderr"
run 1 exn "${hello[@]}" --out existing --print-reachability
[[ ! -s $stdout ]] || fail 'rejected build printed a reachability report'
run 2 exn check hello.ex --native --print-reachability
run 2 exn "${hello[@]}" --print-reachability --print-reachability
[[ $(<existing) == 'retain me' ]] || fail 'build replaced the existing output'

ln -s "$ffi_fixture/libexnative-fixture.a" 'foreign library.a' || fail 'could not link FFI archive'
foreign=("$ffi_source" --entry NativeCScalars.main/0 --native)
run 0 "$ffi_fixture/oracle"
cp -- "$stdout" "$scratch/ffi-expected" || fail 'could not save FFI reference output'
for profile in --release --fast; do
    filename="foreign ${profile#--}"
    run 0 exn build "${foreign[@]}" "$profile" --link-static 'foreign library.a' --out "$filename"
    run 0 "./$filename"
    cmp -s "$stdout" "$scratch/ffi-expected" || fail 'FFI output differs from C reference'
done
printf 'invalid library data' >invalid.a
run 1 exn build "${foreign[@]}" --release --link-static invalid.a --out failed-foreign
contains "$stderr" 'expected a static archive'
[[ ! -e failed-foreign && ! -L failed-foreign ]] || fail 'invalid archive left a build output'

ln -s -- "$shared_source" shared.ex || fail 'could not link the shared library fixture'
shared=(shared.ex --entry NativeSharedLibrary.main/0 --native --dynamic)
shared_output=$'library\nvalue\n31\n32\n211\n33\n2.5\n24\n54\n'
# The conventional interpreter on NixOS is the nix-ld shim. Give the test
# an explicit development ABI instead of depending on the caller's shell.
run 0 env NIX_LD="$gnu_loader" NIX_LD_LIBRARY_PATH="$gnu_library_path" \
    exn run "${shared[@]}" --debug -- "$shared_libraries/library one.so" "$shared_libraries/library two.so"
output "$shared_output"
run 0 exn build "${shared[@]}" --release --out shared-app
run 0 readelf -lW shared-app
contains "$stdout" '[Requesting program interpreter: /lib64/ld-linux-x86-64.so.2]'
run 0 readelf -dW shared-app
if grep -Eq '\((RPATH|RUNPATH)\)|/nix/store/' "$stdout"; then
    fail 'GNU application metadata contains a development search path'
fi
if grep -aFq '/nix/store/' shared-app; then fail 'GNU application embeds a store path'; fi

# Nix-built glibc defaults to store search directories. Point it at the
# conventional directory in the empty root. Neither the dynamic executable
# nor the loader can access those original store directories in this test.
run 0 bwrap --unshare-all --die-with-parent \
    --ro-bind "$PWD/shared-app" /application \
    --ro-bind "$gnu_loader" /lib64/ld-linux-x86-64.so.2 \
    --ro-bind "${gnu_loader%/*}/libc.so.6" /lib64/libc.so.6 \
    --ro-bind "${gnu_loader%/*}/libm.so.6" /lib64/libm.so.6 \
    --ro-bind "${gnu_library_path##*:}/libgcc_s.so.1" /lib64/libgcc_s.so.1 \
    --ro-bind "$shared_libraries/library one.so" '/library one.so' \
    --ro-bind "$shared_libraries/library two.so" '/library two.so' \
    --clearenv --setenv PATH /unavailable --setenv LD_LIBRARY_PATH /lib64 \
    /application '/library one.so' '/library two.so'
output "$shared_output"
[[ ! -s $stderr ]] || fail 'stderr from isolated GNU application'
run 2 exn build "${shared[@]}" --small
contains "$stderr" '--dynamic requires the release or debug profile'

printf 'ExNative public build and empty-root deployment passed\n'
