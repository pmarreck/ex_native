defmodule NativeLocalCallFrame do
  def main do
    [mode] = System.argv()
    {first, second} = pair()
    {pid, reference} = spawn_monitor(if(mode == "first", do: first, else: second))

    receive do
      {:DOWN, ^reference, :process, ^pid, {%RuntimeError{message: "failed"}, frames}} ->
        Enum.each(frames, &print_frame/1)
    after
      3000 -> raise("missing source frames")
    end
  end

  defp pair, do: {fn -> done(first()) end, fn -> done(second()) end}

  defp first, do: if(System.argv() == ["ok"], do: "first", else: raise("failed"))
  defp second, do: if(System.argv() == ["ok"], do: "second", else: raise("failed"))
  defp done(term), do: IO.puts(term)

  defp print_frame({__MODULE__, name, arity, _}) when is_integer(arity) do
    IO.puts(name)
    IO.puts(arity)
  end
end
