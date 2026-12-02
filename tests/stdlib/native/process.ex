# The Process functions that compile for the native target, built from
# ExNative's own Process and compared with BEAM's output (flake check
# stdlibNative). The BEAM differential (differential.exs) covers the rest;
# functions that need other processes need the actor target.
defmodule NativeStdlibProcess do
  def main do
    IO.inspect(Process.get(:counter))
    IO.inspect(Process.put(:counter, 1))
    IO.inspect(Process.get(:counter, 0))
    IO.inspect(Process.put(:counter, 2))
    IO.inspect(Process.delete(:counter))
    IO.inspect(Process.delete(:counter))
    IO.inspect(Process.get(:counter, :gone))
    IO.inspect(:erlang.put(:counter, :undefined))
    IO.inspect(Process.get(:counter, :gone))
    IO.inspect(Process.delete(:counter))
    IO.inspect(:erlang.get(:counter))
    IO.inspect(Process.sleep(0))
    IO.inspect(Process.sleep(1))
    IO.inspect(Process.get_label())
    IO.inspect(Process.set_label(:native_stdlib))
    IO.inspect(Process.get_label())
  end
end
