defmodule Xml do
  # A small XML example for elements, text and double-quoted attributes.
  def parse(xml) when is_binary(xml) do
    {tree, ""} = element(String.trim(xml), false)
    tree
  end

  defp element("<" <> rest, parent_has_attributes) do
    [head, rest] = String.split(rest, ">", parts: 2)
    [tag | attribute_source] = String.split(head, ~r/\s+/u, parts: 2)
    attributes =
      attribute_source
      |> Enum.join()
      |> then(&Regex.scan(~r/([\w:.-]+)\s*=\s*"([^"]*)"/u, &1, capture: :all_but_first))
      |> Map.new(fn [key, value] -> {key, value} end)

    has_attributes = parent_has_attributes or map_size(attributes) > 0
    {rest, children, text} = contents(rest, tag, has_attributes, [], [])
    value = if children == [], do: text |> Enum.reverse() |> IO.iodata_to_binary(), else: children
    {%{tag => shape(value, attributes, parent_has_attributes)}, rest}
  end

  defp contents("</" <> rest, tag, _has_attributes, children, text) do
    closing = tag <> ">"
    true = String.starts_with?(rest, closing)
    {String.replace_prefix(rest, closing, ""), children, text}
  end

  defp contents("<" <> _ = rest, tag, has_attributes, children, text) do
    {child, rest} = element(rest, has_attributes)
    contents(rest, tag, has_attributes, [child | children], text)
  end

  defp contents(rest, tag, has_attributes, children, text) do
    [chunk, rest] = String.split(rest, "<", parts: 2)
    contents("<" <> rest, tag, has_attributes, children, [chunk | text])
  end

  # Preserve the sample's original output shape, including sibling order.
  defp shape(value, attributes, true), do: %{attribs: attributes, vals: List.wrap(value)}
  defp shape(value, attributes, false) when map_size(attributes) > 0,
    do: %{attribs: attributes, vals: value}

  defp shape([child], _attributes, false), do: child
  defp shape(value, _attributes, false), do: value
end

defmodule NativeXmlInspect do
  def main do
    [source] = System.argv()
    try do
      IO.puts(inspect(Xml.parse(source), custom_options: [sort_maps: true]))
    rescue
      MatchError -> IO.puts("match error")
      FunctionClauseError -> IO.puts("clause error")
    end
  end
end

defmodule NativeXmlChecks do
  @compile {:no_warn_undefined, ExNative.ETF}

  def raw_bytes do
    [text] = System.argv()
    IO.puts(IO.iodata_to_binary(<<0, 255>>) === <<0, 255>>)
    IO.puts(IO.iodata_to_binary([<<0>>, text, <<255>>]) === <<0, text::binary, 255>>)
    IO.puts(IO.iodata_to_binary([]) === <<>>)
  end

  def uncaught do
    [source] = System.argv()
    Xml.parse(source)
  end

  def etf do
    ExNative.ETF.serve_term(:binary, &Xml.parse/1)
  end
end
