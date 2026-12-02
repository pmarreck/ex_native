defmodule ExNativeRustRanks do
  @compile {:no_warn_undefined, ExNative.FFI}
  @ranks "uint64_t exnative_example_byte_rank_sum(const uint8_t *bytes, size_t length)"

  def main do
    bytes = <<255, 17, 255, 0>>
    IO.puts(rank_sum(bytes))
    IO.puts(rank_sum(<<>>))
    IO.puts(rank_sum(:binary.copy(<<1>>, 65_536)))
    IO.puts(rank_sum(:binary.copy(<<1>>, 65_537)))
    IO.puts(rank_sum(<<3, 2, 1>>))
    IO.puts(rank_sum(bytes))
    IO.puts(bytes == <<255, 17, 255, 0>>)
  end

  defp rank_sum(bytes), do: ExNative.FFI.call(@ranks, [bytes])
end
