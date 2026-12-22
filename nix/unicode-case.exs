# Derive scalar case mappings and Greek context from the pinned Elixir runtime.
[output] = System.argv()
File.mkdir_p!(output)

defmodule NativeCaseData do
  def build(output) do
    points = Stream.concat(0..0xD7FF, 0xE000..0x10FFFF)
    uppercase = mappings(points, &String.upcase/1)
    lowercase = mappings(points, &String.downcase/1)
    titlecase = mappings(points, &:string.titlecase/1)

    {cased, ignorable} =
      Enum.reduce(points, {[], []}, fn point, {cased, ignorable} = acc ->
        character = <<point::utf8>>

        cond do
          final_sigma?(character <> "Σ") -> {extend(cased, point), ignorable}
          final_sigma?("A" <> character <> "Σ") -> {cased, extend(ignorable, point)}
          true -> acc
        end
      end)

    write_mappings(output, "UPPERCASE", uppercase)
    write_mappings(output, "LOWERCASE", lowercase)
    write_mappings(output, "TITLECASE", titlecase)
    write_mappings(output, "OTP_UPPER", mappings(points, &:string.uppercase/1))
    write_mappings(output, "OTP_LOWER", mappings(points, &:string.lowercase/1))
    write_mappings(output, "OTP_FOLD", mappings(points, &:string.casefold/1))
    File.write!(Path.join(output, "greek.rs"), [intervals("CASED", cased), intervals("IGNORABLE", ignorable)])
  end

  defp mappings(points, transform) do
    {single, expanded} =
      Enum.reduce(points, {[], []}, fn point, {single, expanded} = acc ->
        character = <<point::utf8>>

        case transform.(character) do
          ^character -> acc
          <<mapped::utf8>> -> {[{point, mapped} | single], expanded}
          bytes -> {single, [{point, bytes} | expanded]}
        end
      end)

    {Enum.reverse(single), Enum.reverse(expanded)}
  end

  defp write_mappings(output, name, {single, expanded}) do
    scalar = for {point, mapped} <- single, do: ["    (", rust_char(point), ", ", rust_char(mapped), "),\n"]

    expansion =
      for {point, bytes} <- expanded do
        escaped = for <<mapped::utf8 <- bytes>>, do: rust_escape(mapped)
        ["    (", rust_char(point), ", \"", escaped, "\"),\n"]
      end

    File.write!(Path.join(output, String.downcase(name) <> ".rs"), [
      "static ", name, "_SCALARS: &[(char, char)] = &[\n", scalar, "];\n",
      "static ", name, "_EXPANSIONS: &[(char, &str)] = &[\n", expansion, "];\n"
    ])
  end

  defp rust_char(point), do: ["'", rust_escape(point), "'"]
  defp rust_escape(point), do: ["\\u{", Integer.to_string(point, 16), "}"]
  defp final_sigma?(text), do: String.ends_with?(String.downcase(text, :greek), "ς")

  defp extend([{start, last} | rest], point) when point == last + 1, do: [{start, point} | rest]
  defp extend(ranges, point), do: [{point, point} | ranges]

  defp intervals(name, ranges) do
    entries = for {start, last} <- Enum.reverse(ranges), do: "    (#{start}, #{last}),\n"
    ["static ", name, ": &[(u32, u32)] = &[\n", entries, "];\n"]
  end
end

NativeCaseData.build(output)
