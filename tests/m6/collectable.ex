defmodule NativeCollectBuffer do
  defstruct seed: "initial"
end

defimpl Collectable, for: NativeCollectBuffer do
  def into(%NativeCollectBuffer{seed: initial}) do
    IO.puts("into")

    {initial,
     fn
       _state, {:cont, item} ->
         IO.puts(item)
         item

       state, :done ->
         IO.puts("done")
         if state === "done-error", do: raise("done failed"), else: %NativeCollectBuffer{seed: state}

       state, :halt ->
         IO.puts("halt")
         IO.puts(initial)
         IO.puts(state)
         if state === "halt-error", do: raise("halt failed"), else: :ok
     end}
  end
end

defmodule NativeCustomCollection do
  def main do
    mode = List.first(System.argv(), "ok")

    result =
      for word <- words(mode), into: seed(mode), uniq: true do
        IO.puts("yield")

        if (mode === "body-error" or mode === "halt-error") and word === "b" do
          raise "body failed"
        else
          word
        end
      end

    %NativeCollectBuffer{seed: value} = result
    IO.puts(value)
  end

  def empty do
    result = for value <- [], into: seed("ok"), do: value
    %NativeCollectBuffer{seed: value} = result
    IO.puts(value)
  end

  defp seed(mode) do
    IO.puts("seed")
    %NativeCollectBuffer{seed: if(mode === "halt-error", do: mode, else: "initial")}
  end

  defp words(mode) do
    IO.puts("source")
    if mode === "done-error", do: ["done-error"], else: ["a", "b", "a"]
  end
end
