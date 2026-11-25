defmodule DoWhat do
  def take_a_do(kwl) do
    the_do = kwl[:do]
    IO.inspect the_do
  end
end

defmodule OriginalDoWhat do
  def main do
    DoWhat.take_a_do do
      IO.puts "Now"
      "what is the meaning"
    end
  end
end

defmodule NativeKeywordLookup do
  def main do
    [input] = System.argv()

    opts =
      case input do
        "mixed" -> [{:flag, 30}, {:name, "written"}, {:name, "later"}]
        "binary" -> [name: input, name: "second"]
        _ -> []
      end

    key = if input == "mixed", do: :flag, else: :name
    observed = IO.inspect(Access.get(mark(opts, "list"), mark(key, "key"), mark(:fallback, "default")))
    IO.puts(observed === Keyword.get(opts, key, :fallback))
    IO.inspect(opts[:name])
    IO.inspect(%{input => :single})
    IO.inspect(Keyword.get([name: mark("once", "entry")], :name))
    IO.inspect(:こんにちは世界)
  end

  defp mark(value, name) do
    IO.puts(name)
    value
  end
end
