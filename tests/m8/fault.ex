defmodule NativeActorFault do
  @compile {:no_warn_undefined, ExNative.FFI}

  def main do
    parent = self()

    sibling =
      spawn(fn ->
        send(parent, :sibling_ready)

        receive do
          :probe -> send(parent, :sibling_survived)
        end
      end)

    receive do
      :sibling_ready -> IO.puts("sibling ready")
    after
      1000 -> raise "sibling failed to start"
    end

    {faulting, monitor} =
      spawn_monitor(fn ->
        IO.puts("actor touching protected page")
        ExNative.FFI.call("int32_t exnative_touch_protected_page(void)", [])
      end)

    receive do
      {:DOWN, ^monitor, :process, ^faulting, _} ->
        IO.puts("monitor notified")
        send(sibling, :probe)

        receive do
          :sibling_survived -> IO.puts("sibling survived")
        after
          1000 -> raise "sibling failed to reply"
        end
    after
      1000 -> raise "actor fault timed out"
    end
  end
end
