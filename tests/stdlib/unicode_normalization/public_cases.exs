defmodule UnicodeNormalizationPublicCases do
  def run(corpus, output) do
    File.open!(Path.join(output, "covered-scalars"), [:write], fn scalars ->
      File.open!(Path.join(output, "string.inputs"), [:write], fn arguments ->
        File.open!(Path.join(output, "string.expected"), [:write], fn expected ->
          for line <- File.stream!(corpus) do
            [source_hex, nfc, nfd, nfkc, nfkd] =
              line |> String.trim_trailing("\n") |> String.split("\t")

            source = Base.decode16!(source_hex, case: :lower)

            if String.valid?(source) do
              case source do
                <<point::utf8>> -> IO.puts(scalars, point)
                _ -> :ok
              end

              write_cases(source, source_hex, [nfc, nfd, nfkc, nfkd], arguments, expected)
            end
          end
        end)
      end)
    end)
  end

  defp write_cases(source, source_hex, [_, nfd, _, nfkd] = forms, arguments, expected) do
    normalizations = Enum.map_join(forms, "\t", fn form -> form <> "\t" <> form end)

    for offset <- 0..byte_size(source),
        offset == byte_size(source) or :binary.at(source, offset) not in 0x80..0xBF do
      <<left::binary-size(^offset), right::binary>> = source
      input = Enum.join([source_hex, nfd, nfkd, hex(left), hex(right)], ":")
      IO.puts(arguments, input)
      IO.puts(expected, input <> "\t" <> normalizations <> "\ttrue\t#{nfd == nfkd}\tfalse")
    end
  end

  defp hex(bytes), do: Base.encode16(bytes, case: :lower)
end

[corpus, output] = System.argv()
UnicodeNormalizationPublicCases.run(corpus, output)
