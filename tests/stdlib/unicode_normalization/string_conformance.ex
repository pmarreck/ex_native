defmodule NativeStringNormalizationConformance do
  def main do
    Enum.each(System.argv(), &observe/1)
  end

  def observe(input) do
    [source, canonical, compatible, left, right] =
      Enum.map(String.split(input, ":"), &:binary.decode_hex/1)

    forms =
      for form <- [:nfc, :nfd, :nfkc, :nfkd] do
        normalized = String.normalize(source, form)
        rejoined = :erlang.iolist_to_binary([String.normalize(left, form), String.normalize(right, form)])
        [hex(normalized), hex(String.normalize(rejoined, form))]
      end

    equivalent = [
      String.equivalent?(source, canonical),
      String.equivalent?(source, compatible),
      String.equivalent?(source, :erlang.iolist_to_binary([source, "x"]))
    ]

    IO.puts(Enum.join([input | List.flatten(forms) ++ equivalent], "\t"))
  end

  defp hex(binary), do: Base.encode16(binary, case: :lower)
end
