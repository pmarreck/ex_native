defmodule NativeActorReasons do
  def main do
    try do
      throw("caught throw")
    catch
      value -> IO.puts(value)
    end

    {child, ref} = spawn_monitor(fn -> exit({:shutdown, "reason payload"}) end)

    receive do
      {:DOWN, ^ref, :process, ^child, {:shutdown, detail}} -> IO.puts(detail)
    after
      3_000 -> raise "missing structured monitor reason"
    end

    {target, target_ref} =
      spawn_monitor(fn -> receive do :result -> :ok end end)

    IO.puts(Process.exit(target, 17))

    receive do
      {:DOWN, ^target_ref, :process, ^target, reason} when is_integer(reason) -> IO.puts(reason)
    after
      3_000 -> raise "missing numeric monitor reason"
    end

    Process.flag(:trap_exit, true)
    linked = spawn_link(fn -> exit({:normal, "linked reason"}) end)

    receive do
      {:EXIT, ^linked, {:normal, detail}} -> IO.puts(detail)
    after
      3_000 -> raise "missing structured link reason"
    end
  end
end
