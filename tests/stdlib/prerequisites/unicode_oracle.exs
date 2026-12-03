[test_data, output] = System.argv()

defmodule NormalizationOracle do
  @forms [:characters_to_nfc_binary, :characters_to_nfd_binary,
          :characters_to_nfkc_binary, :characters_to_nfkd_binary]

  def run(test_data, output) do
    true = File.read!(test_data) |> String.starts_with?("# NormalizationTest-16.0.0.txt")
    {16, 0} = :unicode_util.spec_version()

    inputs =
      test_data
      |> File.stream!()
      |> Stream.map(fn line -> line |> String.split("#", parts: 2) |> hd() |> String.trim() end)
      |> Stream.reject(fn line -> line == "" or String.starts_with?(line, "@") end)
      |> Enum.reduce(%{}, &normalization_row/2)

    pairs = for left <- 0..255, right <- 0..255, do: <<left, right>>
    malformed =
      for prefix <- ["", "a", "e\u0301", "ﬁ", "가", "🇺🇸", "©", "😀", "😀a", "؀😀",
                     "😀\u0301", "😀\u093E", "😀\u200D", "😀\u200D🦰", "😀\u200D\u200D",
                     "😀\u200D\u0301", <<0, 0x1F600::utf8>>],
          bad <- [<<0xFF>>, <<0xC2>>, <<0xE2, 0x82>>, <<0xED, 0xA0, 0x80>>, <<0xF4, 0x90, 0x80, 0x80>>],
          tail <- ["", "x", "é", <<0x80>>],
          do: prefix <> bad <> tail

    cases = Enum.uniq(Enum.sort(Map.keys(inputs)) ++ [<<>> | pairs] ++ malformed)
    File.open!(output, [:write], fn file ->
      for bytes <- cases do
        results = Enum.map(@forms, &reference(&1, bytes))

        case Map.fetch(inputs, bytes) do
          {:ok, expected} when expected != results ->
            raise "pinned OTP differs from the UCD conformance row for #{hex(bytes)}: " <>
                    "#{inspect(Enum.map(results, &encode/1))} != #{inspect(Enum.map(expected, &encode/1))}"

          _ -> :ok
        end

        IO.puts(file, Enum.join([hex(bytes) | Enum.map(results, &encode/1)], "\t"))
      end
    end)

    IO.puts("#{map_size(inputs)} distinct Unicode 16 conformance inputs")
    IO.puts("#{length(cases)} total binary inputs, #{length(cases) * length(@forms)} OTP comparisons")
  end

  defp normalization_row(line, inputs) do
    [source, c, d, kc, kd, ""] = String.split(line, ";")
    [source, c, d, kc, kd] = Enum.map([source, c, d, kc, kd], &from_codepoints/1)
    expected = [{source, [c, d, kc, kd]}, {c, [c, d, kc, kd]}, {d, [c, d, kc, kd]},
                {kc, [kc, kd, kc, kd]}, {kd, [kc, kd, kc, kd]}]

    Enum.reduce(expected, inputs, fn {bytes, forms}, acc ->
      Map.update(acc, bytes, forms, fn known -> ^forms = known end)
    end)
  end

  defp from_codepoints(hexes) do
    for hex <- String.split(hexes), into: <<>>, do: <<String.to_integer(hex, 16)::utf8>>
  end

  defp hex(bytes), do: Base.encode16(bytes, case: :lower)
  defp encode(binary) when is_binary(binary), do: hex(binary)
  defp encode({:error, prefix, suffix}), do: hex(prefix) <> ":" <> hex(suffix)
  defp encode(:badarg), do: "badarg"

  defp reference(form, bytes) do
    apply(:unicode, form, [bytes])
  rescue
    ArgumentError -> :badarg
  end
end

NormalizationOracle.run(test_data, output)
