defmodule NativeActorReferences do
  def main do
    parent = self()
    first = make_ref()
    second = make_ref()
    IO.puts(is_reference(first))
    IO.puts(not is_reference(parent))
    IO.puts(first !== second)
    IO.puts(Process.alive?(parent))

    child =
      spawn(fn ->
        receive do
          {:probe, ^second} -> send(parent, {:answer, second})
        end
      end)

    IO.puts(Process.alive?(child))
    send(child, {:probe, second})

    receive do
      {:answer, ^first} -> IO.puts("wrong reference")
      {:answer, ^second} -> IO.puts("matched reference")
    after
      3_000 -> raise "worker did not answer"
    end
  end
end
