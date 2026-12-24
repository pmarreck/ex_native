defmodule NativeReleasePanic do
  # release-panic.rs replaces main/0. Its calls keep the runtime functions
  # that the Rust code uses in the generated program.
  def main do
    {pid, reference} = spawn_monitor(fn -> :ok end)

    receive do
      {:DOWN, ^reference, :process, ^pid, reason} -> IO.puts(reason)
    after
      3_000 -> IO.puts("timeout")
    end

    child = spawn(fn -> :ok end)
    IO.puts(Process.alive?(child))
  end
end
