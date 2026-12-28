#!/usr/bin/env bash
set -euo pipefail

# Pairs in a recursive helper can be states, not keyword options.
# Count emitted bodies directly, independently of compiler speed.
for states in 20 40; do
  {
    echo 'defmodule BootStates do'
    echo '  @on_load :init'
    echo '  def init, do: walk({:state, :s1})'
    for ((i=1; i<states; i++)); do
      printf '  def walk({:state, :s%d}), do: walk({:state, :s%d})\n' "$i" "$((i+1))"
    done
    printf '  def walk({:state, :s%d}), do: :ok\n' "$states"
    echo '  def main, do: :ok'
    echo 'end'
  # parser corpus: captured boot-states
  } >"states-$states.ex"
  capture_parser_source boot-states "states-$states.ex"
  exn emit-rust "states-$states.ex" --native --entry BootStates.main/0 --out-dir "states-$states"
  bodies=$(jq -e '[.functions | keys[] | select(startswith("BootStates.walk"))] | length' \
    "states-$states/reachability.json")
  test "$bodies" -gt 0
  test "$bodies" -le 2
  if [[ $states == 20 ]]; then
    first_count=$bodies
  else
    test "$bodies" = "$first_count"
  fi
done

# Acyclic helpers can also double their distinct argument sets at each
# level. Count the final function's bodies, including the shared fallback.
{
  echo 'defmodule BootBranches do'
  echo '  @on_load :init'
  echo '  def init do'
  echo '    step1({:key, :initial})'
  echo '    :ok'
  echo '  end'
  for ((i=1; i<=8; i++)); do
    printf '  def step%d({k, v}) do\n' "$i"
    printf '    step%d({k, v})\n' "$((i+1))"
    printf '    step%d({k, if(System.get_env("BOOT%d"), do: v, else: :choice%d)})\n' "$((i+1))" "$i" "$i"
    echo '  end'
  done
  echo '  def step9({_, v}), do: IO.puts(Atom.to_string(v))'
  echo '  def main, do: :ok'
  echo 'end'
# parser corpus: captured boot-states
} >branches.ex
capture_parser_source boot-states branches.ex
exn emit-rust branches.ex --native --entry BootBranches.main/0 --out-dir branches
jq -e '[.functions | keys[] | select(startswith("BootBranches.step9"))]
  | length > 0 and length <= 17' branches/reachability.json

# Embedded releases validate with the build settings, even when no entry
# reaches the module. Runtime configuration only affects subsequent calls.
mkdir -p package/{lib,config,tool/lib}
cat > package/tool/mix.exs <<'EX'
defmodule Tool.MixProject do
  use Mix.Project
  def project, do: [app: :tool, version: "0.1.0"]
  def application, do: [extra_applications: [:inets]]
end
EX
cat > package/tool/lib/tool.ex <<'EX'
defmodule Tool do
  @on_load :load
  def load, do: IO.puts("build-only tool loaded")
end
EX
cat > package/mix.exs <<'EX'
defmodule HookApp.MixProject do
  use Mix.Project
  def project, do: [app: :hook_app, version: "0.1.0", deps: [{:tool, path: "tool", runtime: false}]]
  def application, do: [extra_applications: [:logger, :crypto]]
end
EX
cat > package/config/config.exs <<'EX'
import Config
config :hook_app, :adapter, BuildAdapter
config :hook_app, Mailer, adapter: BuildAdapter
config :hook_app, Mixed, adapter: BuildAdapter, port: 465, relay: "local", token: {:system, "MAIL_KEY"}
EX
cat > package/config/runtime.exs <<'EX'
import Config
config :hook_app, :seen, Configured.build_adapter?()
config :hook_app, :adapter, RuntimeAdapter
config :hook_app, Mailer, adapter: RuntimeAdapter, key: System.get_env("MAIL_KEY")
config :hook_app, Later, adapter: RuntimeAdapter, key: System.get_env("MAIL_KEY")
EX
cat > package/lib/app.ex <<'EX'
defmodule BuildAdapter do
  def report, do: IO.puts("build")
  def validate, do: :ok
end
defmodule RuntimeAdapter do
  def report, do: IO.puts("runtime")
  def validate_dependency, do: {:error, [:missing]}
end
defmodule MailerConfig do
  def parse(app, mailer, base, overrides) do
    base |> Keyword.merge(Application.get_env(app, mailer, [])) |> Keyword.merge(overrides)
  end

  def interpolate(config) do
    Enum.map(config, fn
      {key, {:system, variable}} -> {key, System.get_env(variable)}
      {key, value} -> {key, value}
    end)
  end

  def validate(adapter) do
    with adapter when not is_nil(adapter) <- adapter,
         {:module, _} <- Code.ensure_compiled(adapter),
         true <- function_exported?(adapter, :validate_dependency, 0),
         :ok <- adapter.validate_dependency() do
      :ok
    else
      skip when skip in [nil, false] -> :ok
      {:error, _} -> :abort
    end
  end
end
defmodule Mailer do
  # Only the runtime adapter has a failing check. A call through an
  # unknown module must not recursively target this callback either.
  @on_load :validate_dependency
  def validate_dependency do
    config = MailerConfig.parse(:hook_app, __MODULE__, [otp_app: :hook_app], [])
    # A mapper and its enclosing helper must preserve adapter choices.
    # The same pair layout below needs a different dispatch target.
    mapped = MailerConfig.interpolate(config)
    :ok = MailerConfig.validate(Keyword.get(mapped, :adapter))
    other = MailerConfig.interpolate([adapter: RuntimeAdapter])
    :abort = MailerConfig.validate(Keyword.get(other, :adapter))
    mixed = MailerConfig.parse(:hook_app, Mixed, [otp_app: :hook_app], []) |> MailerConfig.interpolate()
    BuildAdapter = Keyword.get(mixed, :adapter)
    :ok = MailerConfig.validate(Keyword.get(mixed, :adapter))
    later = MailerConfig.parse(:hook_app, Later, [otp_app: :hook_app], []) |> MailerConfig.interpolate()
    nil = Keyword.get(later, :adapter)
    :ok = MailerConfig.validate(Keyword.get(later, :adapter))
    MailerConfig.validate(Keyword.get(config, :adapter))
  end
end
defmodule Configured do
  # Both the hook and runtime.exs call this same helper before the write.
  def build_adapter? do
    adapter = Application.fetch_env!(:hook_app, :adapter)
    function_exported?(adapter, :validate, 0)
  end

  def check_phase do
    IO.inspect({Application.fetch_env!(:hook_app, :seen), build_adapter?()})
  end

  def use_it do
    adapter = Application.fetch_env!(:hook_app, :adapter)
    if function_exported?(adapter, :report, 0), do: adapter.report(), else: raise("missing")
  end

end
defmodule Unused do
  @on_load {:load, 0}
  defp load do
    true = Code.ensure_loaded?(IEx)
    true = Code.ensure_loaded?(:sasl)
    true = Code.ensure_loaded?(Logger)
    true = Code.ensure_loaded?(:crypto)
    false = Code.ensure_loaded?(:httpc)
    false = Code.ensure_loaded?(Tool)
    true = Configured.build_adapter?()
    Configured.use_it()
    validate(System.get_env("LOAD_RESULT"))
  end

  defp validate("return"), do: :abort
  defp validate("raise"), do: raise("startup refused")
  defp validate(_), do: :ok
end
defmodule HookApp do
  @on_load :init
  def init, do: IO.puts("init")

  def main do
    Configured.check_phase()
    Configured.use_it()
    Configured.use_it()
  end

  def concurrent do
    Configured.check_phase()
    first = Task.async(fn -> Configured.use_it() end)
    second = Task.async(fn -> Configured.use_it() end)
    Task.await(first)
    Task.await(second)
  end
end
EX
for target in native actor; do
  entry=main
  if [[ $target = actor ]]; then
    entry=concurrent
    # Separate loader processes must not leave their dictionaries in
    # the next loader or in the application's root.
    sed -i '/defp load do/a\    Process.put(:boot_marker, :from_loader)
      s/def init, do: IO.puts("init")/def init do\n    IO.inspect(Process.get(:boot_marker, :absent))\n    Process.put(:boot_marker, :from_init)\n    IO.puts("init")\n  end/
      /def concurrent do/a\    IO.inspect(Process.get(:boot_marker, :absent))' package/lib/app.ex
    printf '%s\n' build :absent init :absent '{true, false}' runtime runtime >expected
  else
    printf '%s\n' build init '{true, false}' runtime runtime >expected
  fi
  exn emit-rust package "--$target" --entry "HookApp.$entry/0" --out-dir "$target"
  build_independent_program "$target"
  for workers in 1 4; do
    exe="$target/target/debug/exnative-application"
    env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" "$exe" >actual 2>stderr
    test ! -s stderr
    diff -u expected actual
    for failure in return raise; do
      status=0
      env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" LOAD_RESULT="$failure" \
        "$exe" >actual 2>stderr || status=$?
      test "$status" = 1
      diff -u <(echo build) actual
      if [[ $failure = return ]]; then
        grep -F '** (MatchError)' stderr
        grep -F ':abort' stderr
      else
        grep -Fx '** (RuntimeError) startup refused' stderr
      fi
    done
  done
done

# Synchronize on a request from the entry so the child reads after
# runtime.exs, even on a single worker. The same helper must observe
# different values in the callback and its child.
mkdir -p late/{lib,config}
cat >late/mix.exs <<'EX'
defmodule Late.MixProject do
  use Mix.Project
  def project, do: [app: :late, version: "0.1.0"]
end
EX
cat >late/config/config.exs <<'EX'
import Config
config :late, :opts, mode: :build
EX
cat >late/config/runtime.exs <<'EX'
import Config
config :late, :opts, mode: :runtime
EX
cat >late/lib/late.ex <<'EX'
defmodule LateConfig do
  def read, do: Application.get_env(:late, :opts)
end
defmodule Reader do
  use GenServer
  def start_link(_), do: GenServer.start_link(__MODULE__, [], name: :supervised_reader)
  @impl GenServer
  def init(_), do: {:ok, LateConfig.read()}
  @impl GenServer
  def handle_call(:get, _from, first), do: {:reply, {first, LateConfig.read()}, first}
end
defmodule Late do
  @on_load :init

  def init do
    first = LateConfig.read()
    pid = spawn(fn ->
      receive do
        {:read, caller} -> send(caller, {:result, first, LateConfig.read()})
      end
    end)
    true = Process.register(pid, :late_reader)
    {:ok, _} = GenServer.start(Reader, [], name: :direct_reader)
    {:ok, group} = Supervisor.start_link([Reader], strategy: :one_for_one)
    true = Process.unlink(group)
    :ok
  end

  def main do
    send(:late_reader, {:read, self()})
    receive do
      {:result, first, second} -> IO.inspect({first, second})
    end
    IO.inspect(GenServer.call(:direct_reader, :get))
    IO.inspect(GenServer.call(:supervised_reader, :get))
  end
end
EX
exn emit-rust late --actor --entry Late.main/0 --out-dir late-reader
build_independent_program late-reader
for workers in 1 4; do
  env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
    late-reader/target/debug/exnative-application >actual 2>stderr
  test ! -s stderr
  pair='{[mode: :build], [mode: :runtime]}'
  diff -u <(printf '%s\n' "$pair" "$pair" "$pair") actual
done

# The client can be analyzed before the server, both in a load callback
# and in the entry. Reuse a call that runs on both sides of server start.
cat >waiting.ex <<'EX'
defmodule ValueServer do
  use GenServer
  @impl GenServer
  def init(value), do: {:ok, value}
  @impl GenServer
  def handle_call(:get, _, value), do: {:reply, {:v, value}, value}
end
defmodule Client do
  def ask, do: GenServer.call(:value_server, :get)
  def wait do
    receive do
      {:go, caller} -> send(caller, {:got, ask()})
    end
  end
end
defmodule Waiting do
  @on_load :init
  def init do
    true = Process.register(spawn(fn -> Client.wait() end), :early)
    :ok
  end
  def main do
    other = spawn(fn -> Client.wait() end)
    IO.inspect(try do Client.ask() catch :exit, _ -> :down end)
    {:ok, _} = GenServer.start(ValueServer, 5, name: :value_server)
    send(:early, {:go, self()})
    send(other, {:go, self()})
    receive do {:got, v} -> IO.inspect(v) end
    receive do {:got, v} -> IO.inspect(v) end
    IO.inspect(Client.ask())
  end
end
EX
exn emit-rust waiting.ex --actor --entry Waiting.main/0 --out-dir waiting
build_independent_program waiting
env -i PATH=/unavailable EXN_WORKER_THREADS=1 \
  waiting/target/debug/exnative-application >actual 2>stderr
test ! -s stderr
diff -u <(printf '%s\n' ':down' '{:v, 5}' '{:v, 5}' '{:v, 5}') actual

# Both operations require the correct reply layout on the first pass.
cat >typed.ex <<'EX'
defmodule TypedServer do
  use GenServer
  @impl GenServer
  def init(value), do: {:ok, value}
  @impl GenServer
  def handle_call(:get, _, value), do: {:reply, value, value}
end
defmodule Typed do
  @on_load :init
  def init do
    {:ok, _} = GenServer.start(TypedServer, [1, 2], name: :typed)
    :ok
  end
  def main, do: IO.inspect(Enum.sum(GenServer.call(:typed, :get)))
end
EX
exn emit-rust typed.ex --actor --entry Typed.main/0 --out-dir typed
build_independent_program typed
env -i PATH=/unavailable EXN_WORKER_THREADS=1 \
  typed/target/debug/exnative-application >actual 2>stderr
test ! -s stderr
diff -u <(echo 3) actual
cat >text.ex <<'EX'
defmodule StringServer do
  use GenServer
  @impl GenServer
  def init(value), do: {:ok, value}
  @impl GenServer
  def handle_call(:get, _, value), do: {:reply, value, value}
end
defmodule TupleServer do
  use GenServer
  @impl GenServer
  def init(value), do: {:ok, value}
  @impl GenServer
  def handle_call(:get, _, value), do: {:reply, {:second, value}, value}
end
defmodule Typed do
  @on_load :init
  def init do
    {:ok, _} = GenServer.start(StringServer, "abc", name: :typed)
    :ok
  end
  def main do
    IO.puts("n=" <> GenServer.call(:typed, :get))
    # Replies to this later :get must not change the first call.
    {:ok, other} = GenServer.start(TupleServer, 7)
    IO.inspect(GenServer.call(other, :get))
  end
end
EX
exn emit-rust text.ex --actor --entry Typed.main/0 --out-dir text
build_independent_program text
env -i PATH=/unavailable EXN_WORKER_THREADS=1 \
  text/target/debug/exnative-application >actual 2>stderr
test ! -s stderr
diff -u <(printf '%s\n' n=abc '{:second, 7}') actual

# A helper and a waiting process both see only the first server when
# initially analyzed. The later server returns a different layout.
cat >shared.ex <<'EX'
defmodule NumberServer do
  use GenServer
  @impl GenServer
  def init(value), do: {:ok, value}
  @impl GenServer
  def handle_call(:get, _, value), do: {:reply, value, value}
end
defmodule TaggedServer do
  use GenServer
  @impl GenServer
  def init(value), do: {:ok, value}
  @impl GenServer
  def handle_call(:get, _, value), do: {:reply, {:tag, value}, value}
end
defmodule Shared do
  def ask(pid), do: GenServer.call(pid, :get)
  def main do
    {:ok, first} = GenServer.start(NumberServer, 1)
    IO.inspect(ask(first))
    parent = self()
    child = spawn(fn ->
      receive do
        {:go, pid} -> send(parent, {:got, GenServer.call(pid, :get)})
      end
    end)
    {:ok, second} = GenServer.start(TaggedServer, "x")
    IO.inspect(ask(second))
    IO.inspect(GenServer.call(second, :get))
    send(child, {:go, second})
    receive do {:got, value} -> IO.inspect(value) end
  end
end
EX
exn emit-rust shared.ex --actor --entry Shared.main/0 --out-dir shared
build_independent_program shared
for workers in 1 4; do
  env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
    shared/target/debug/exnative-application >actual 2>stderr
  test ! -s stderr
  tagged='{:tag, "x"}'
  diff -u <(printf '%s\n' 1 "$tagged" "$tagged" "$tagged") actual
done

# A call can be answered by a later callback or by its own return
# value. Wait for the server to save the caller before issuing the cast.
cat >deferred.ex <<'EX'
defmodule ListServer do
  use GenServer
  @impl GenServer
  def init(value), do: {:ok, value}
  @impl GenServer
  def handle_call(:get, _, value), do: {:reply, value, value}
end
defmodule QueueServer do
  use GenServer
  @impl GenServer
  def init(parent), do: {:ok, {:empty, parent}}
  @impl GenServer
  def handle_call(:get, from, {:empty, parent}) when is_pid(parent) do
    send(parent, :waiting)
    {:noreply, {:waiting, from}}
  end
  def handle_call(:get, _, {:full, value} = state), do: {:reply, {:now, value}, state}
  @impl GenServer
  def handle_cast({:put, value}, {:waiting, from}) do
    GenServer.reply(from, "later")
    {:noreply, {:full, value}}
  end
end
defmodule Deferred do
  def main do
    {:ok, a} = GenServer.start(ListServer, [1, 2])
    IO.inspect(Enum.sum(GenServer.call(a, :get)))
    parent = self()
    {:ok, q} = GenServer.start(QueueServer, parent)
    spawn(fn -> send(parent, {:got, GenServer.call(q, :get)}) end)
    receive do :waiting -> GenServer.cast(q, {:put, 5}) end
    receive do {:got, value} -> IO.inspect(value) end
    IO.inspect(GenServer.call(q, :get))
  end
end
EX
exn emit-rust deferred.ex --actor --entry Deferred.main/0 --out-dir deferred
build_independent_program deferred
for workers in 1 4; do
  env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
    deferred/target/debug/exnative-application >actual 2>stderr
  test ! -s stderr
  diff -u <(printf '%s\n' 3 '"later"' '{:now, 5}') actual
done

# An explicit reply can precede a stop without a reply field.
cat >last.ex <<'EX'
defmodule Last do
  use GenServer
  @impl GenServer
  def init(v), do: {:ok, {:more, v}}
  @impl GenServer
  def handle_call(:get, _, {:more, v}), do: {:reply, v, {:last, v}}
  def handle_call(:get, from, {:last, v} = state) do
    GenServer.reply(from, {:final, v})
    {:stop, :normal, state}
  end
  def main do
    {:ok, q} = GenServer.start(Last, 5)
    IO.inspect(GenServer.call(q, :get))
    IO.inspect(GenServer.call(q, :get))
  end
end
EX
exn emit-rust last.ex --actor --entry Last.main/0 --out-dir last
build_independent_program last
for workers in 1 4; do
  env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
    last/target/debug/exnative-application >actual 2>stderr
  test ! -s stderr
  diff -u <(printf '%s\n' 5 '{:final, 5}') actual
done

reject() {
  status=0
  exn check bad.ex --native --entry Bad.main/0 >stdout 2>stderr || status=$?
  test "$status" = 1
  grep -F "$1" stderr
}
cat >bad.ex <<'EX'
defmodule Bad do
  @on_load :missing
  def main, do: :ok
end
EX
reject 'undefined function missing/0 given to @on_load'
cat >bad.ex <<'EX'
defmodule Bad do
  Module.put_attribute(__MODULE__, :on_load, {})
  def main, do: :ok
end
EX
reject '@on_load expects an atom or an {atom, 0} tuple'
cat >bad.ex <<'EX'
defmodule Bad do
  @on_load :init
  @on_load :init
  def init, do: :ok
  def main, do: :ok
end
EX
reject '@on_load attribute can only be set once'
cat >bad.ex <<'EX'
defmodule Bad do
  @on_load :init
  defmacro init(), do: :ok
  def main, do: :ok
end
EX
reject 'macro init/0 given to @on_load'
cat >bad.ex <<'EX'
defmodule Bad do
  @on_load {:init, 1}
  def init(a), do: a
  def main, do: :ok
end
EX
reject '@on_load expects an atom or an {atom, 0} tuple'
