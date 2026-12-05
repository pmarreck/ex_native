defmodule NativeUnicodeCaseContexts do
  def main do
    for input <- System.argv() do
      greek = String.downcase(input, :greek)
      turkic = String.downcase(input, :turkic)
      IO.puts(<<greek::binary, 9, turkic::binary>>)
    end

    :ok
  end
end
