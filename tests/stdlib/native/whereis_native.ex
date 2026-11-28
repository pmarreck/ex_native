# ExNative's own Process defines whereis/1, but its adapter needs the actor
# runtime, so a native build must reject it with the target to use (flake
# check stdlibNative) rather than emit Rust that cannot compile.
defmodule NativeWhereis do
  def main do
    IO.inspect(Process.whereis(:nobody) == nil)
  end
end
