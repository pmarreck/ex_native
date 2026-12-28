#!/usr/bin/env bash
set -euo pipefail
# Embedded releases validate with the build settings, even when no entry
# reaches the module. Runtime configuration only affects subsequent calls.
mkdir -p package/{lib,config}
cat > package/mix.exs <<'EX'
defmodule HookApp.MixProject do
  use Mix.Project
  def project, do: [app: :hook_app, version: "0.1.0"]
end
EX
cat > package/config/config.exs <<'EX'
import Config
config :hook_app, :adapter, BuildAdapter
EX
cat > package/config/runtime.exs <<'EX'
import Config
config :hook_app, :seen, Configured.build_adapter?()
config :hook_app, :adapter, RuntimeAdapter
EX
cat > package/lib/app.ex <<'EX'
defmodule BuildAdapter do
  def report, do: IO.puts("build")
  def validate, do: :ok
end
defmodule RuntimeAdapter do
  def report, do: IO.puts("runtime")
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
