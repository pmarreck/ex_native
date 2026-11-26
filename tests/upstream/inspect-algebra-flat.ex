defmodule NativeFlatInspectDocument do
  defstruct [:text]
end

defimpl Inspect, for: NativeFlatInspectDocument do
  def inspect(%NativeFlatInspectDocument{text: text}, _options), do: document(text)

  defp document(text), do: Inspect.Algebra.concat("<", [text, ">"])
end

defmodule NativeFlatInspectCons do
  defstruct [:text]
end

defimpl Inspect, for: NativeFlatInspectCons do
  def inspect(%NativeFlatInspectCons{text: text}, _options) do
    Inspect.Algebra.concat(["<", ""], Inspect.Algebra.concat(text, ">"))
  end
end

defmodule NativeFlatInspectList do
  defstruct [:text]
end

defimpl Inspect, for: NativeFlatInspectList do
  def inspect(%NativeFlatInspectList{text: text}, _options) do
    ["<", [text, []], ">"]
  end
end

defmodule NativeFlatInspectBadDoc do
  defstruct []
end

defimpl Inspect, for: NativeFlatInspectBadDoc do
  def inspect(_term, _options), do: [65, "bytes"]
end

defmodule NativeFlatInspectBreak do
  defstruct []
end

defimpl Inspect, for: NativeFlatInspectBreak do
  def inspect(_term, _options) do
    Inspect.Algebra.group(
      Inspect.Algebra.concat("left", Inspect.Algebra.concat(Inspect.Algebra.break("~"), "right"))
    )
  end
end

defmodule NativeFlatInspectEmpty do
  defstruct []
end

defimpl Inspect, for: NativeFlatInspectEmpty do
  def inspect(_term, _options), do: []
end

defmodule NativeFlatInspectRaising do
  defstruct [:text]
end

defimpl Inspect, for: NativeFlatInspectRaising do
  def inspect(%NativeFlatInspectRaising{text: text}, _options) do
    if text == "", do: raise("document failed"), else: [text, "!"]
  end
end

defmodule NativeFlatInspection do
  def main do
    [text] = System.argv()
    list = %NativeFlatInspectList{text: text}
    proper = %NativeFlatInspectDocument{text: text}
    improper = %NativeFlatInspectCons{text: text}
    IO.puts(inspect(list))
    IO.puts(inspect(proper))
    IO.puts(inspect(improper))
    IO.puts(inspect({list, proper, improper}, pretty: true, width: 9))
    IO.puts(inspect([improper, list, proper], pretty: true, width: 9))
    IO.puts(inspect({list, [improper], proper}, pretty: true, width: 13))
    IO.inspect([:tag, improper, proper], width: 13)
    IO.puts(inspect(Inspect.Algebra.concat(text, "!")))
    IO.puts(inspect(%NativeFlatInspectEmpty{}))
  end

  def raw do
    IO.puts(inspect(%NativeFlatInspectList{text: "a"}))
  end

  def unsupported do
    IO.puts(inspect(%NativeFlatInspectBadDoc{}))
  end

  def grouped_break do
    IO.puts(inspect(%NativeFlatInspectBreak{}, pretty: true, width: 4))
  end

  def raising do
    [text] = System.argv()
    IO.puts(inspect([%NativeFlatInspectRaising{text: text}]))
  end

  def nested_empty do
    IO.puts(inspect([:start, %NativeFlatInspectEmpty{}, :stop]))
  end
end
