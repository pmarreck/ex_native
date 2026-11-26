defmodule NativeAlignedBufferViews do
  def main do
    source = :binary.copy(List.first(System.argv(), "abc"), 3)
    <<_, tail::binary>> = source
    middle = binary_part(tail, 1, 2)
    appended = source <> "!"
    <<_::1, unaligned::binary-size(2), _::bitstring>> = tail
    IO.inspect({tail, middle, appended})
    IO.inspect({unaligned, binary_part(unaligned, 1, 1), binary_part(tail, byte_size(tail), 0)})
  end
end
