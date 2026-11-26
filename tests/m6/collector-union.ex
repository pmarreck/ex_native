defmodule NativeUnionCounter do
  defstruct [:mode]
end

defimpl Collectable, for: NativeUnionCounter do
  def into(%NativeUnionCounter{mode: mode}) do
    IO.puts("counter setup")
    if mode == "setup", do: raise("setup failed")

    {40,
     fn
       count, {:cont, item} ->
         IO.puts("counter cont " <> item)
         if mode == "callback" and item == "b", do: raise("callback failed")
         count + byte_size(item)

       count, :done ->
         IO.puts("counter done")
         if mode == "done", do: raise("done failed")
         {:counted, count}

       initial, :halt ->
         IO.puts("counter halt #{initial}")
         if mode == "halt", do: raise("halt failed")
     end}
  end
end

defmodule NativeUnionBuffer do
  defstruct [:mode, :prefix]
end

defimpl Collectable, for: NativeUnionBuffer do
  def into(%NativeUnionBuffer{mode: mode, prefix: prefix}) do
    IO.puts("buffer setup")
    if mode == "setup", do: raise("setup failed")

    {prefix,
     fn
       buffer, {:cont, item} ->
         IO.puts("buffer cont " <> item)
         if mode == "callback" and item == "b", do: raise("callback failed")
         buffer <> item

       buffer, :done ->
         IO.puts("buffer done")
         buffer

       initial, :halt ->
         IO.puts("buffer halt #{initial}")
         if mode == "halt", do: raise("halt failed")
     end}
  end
end

defmodule NativeUnsupportedCollector do
  defstruct []
end

defmodule NativeCollectorUnionEntry do
  def main do
    [kind, mode] = System.argv()

    try do
      result =
        for item <- source(mode), into: destination(kind, mode), uniq: true do
          IO.puts("body " <> item)
          if (mode == "body" or mode == "halt") and item == "b", do: raise("body failed")
          item
        end

      IO.inspect(result)
    rescue
      error in RuntimeError -> IO.puts(error.message)
    end
  end

  def unsupported do
    [kind] = System.argv()
    seed = if kind == "counter", do: %NativeUnionCounter{mode: "ok"}, else: %NativeUnsupportedCollector{}
    for item <- ["a"], into: seed, do: item
  end

  defp destination(kind, mode) do
    IO.puts("destination")
    if mode == "seed", do: raise("destination failed")

    if kind == "counter" do
      %NativeUnionCounter{mode: mode}
    else
      %NativeUnionBuffer{mode: mode, prefix: "start:"}
    end
  end

  defp source(mode) do
    IO.puts("source")

    case mode do
      "empty" -> []
      "source" -> raise("source failed")
      _ -> ["a", "b", "a"]
    end
  end
end
