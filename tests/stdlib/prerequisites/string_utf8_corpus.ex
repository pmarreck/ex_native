defmodule NativeStringUtf8Corpus do
  def main do
    for first <- %Range{first: 0, last: 255, step: 1} do
      for second <- %Range{first: 0, last: 255, step: 1} do
        emit(<<first, second>>)
      end
    end

    for first <- %Range{first: 224, last: 247, step: 1} do
      for second <- [0, 127, 128, 143, 144, 159, 160, 191, 192, 255] do
        for third <- [0, 127, 128, 143, 144, 159, 160, 191, 192, 255] do
          emit(<<first, second, third>>)
          emit(<<first, second, third, 128>>)
          emit(<<first, second, third, 255>>)
        end
      end
    end
  end

  defp emit(binary) do
    default = String.replace_invalid(binary)
    custom = String.replace_invalid(binary, <<0, 255>>)
    valid = boolean_byte(String.valid?(binary))
    fast_ascii = boolean_byte(String.valid?(binary, :fast_ascii))
    single = boolean_byte(apply(String, :valid_character?, [binary]))
    frame = <<valid, fast_ascii, single, byte_size(default), default::binary,
      byte_size(custom), custom::binary>>
    IO.write(Base.encode16(frame))
  end

  defp boolean_byte(true), do: 1
  defp boolean_byte(false), do: 0
end
