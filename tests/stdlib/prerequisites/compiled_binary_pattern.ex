defmodule ErlangCompiledBinaryPatternContract do
  def main do
    input = Enum.at(System.argv(), 0, "zabaaba,")
    pattern = Enum.at(System.argv(), 1, "aba")
    single = {tag, reference} = :binary.compile_pattern(pattern)
    again = {tag_again, reference_again} = :binary.compile_pattern([pattern])
    multiple = {tag_multi, reference_multi} = :binary.compile_pattern(["a", pattern])
    {tag_duplicate, _} = :binary.compile_pattern([pattern, pattern])

    IO.inspect({tag, tag_again, tag_multi, tag_duplicate})
    IO.inspect({is_reference(reference), is_reference(reference_again), is_reference(reference_multi)})
    IO.inspect({single === single, single === again})
    IO.inspect(:binary.match(input, single))
    IO.inspect(:binary.matches(input, multiple))
    IO.inspect(:binary.split(input, multiple, [:global, :trim_all]))
    IO.inspect(compile_error(<<>>))
    IO.inspect(compile_error([]))
    IO.inspect(compile_error([pattern, ""]))
    IO.inspect(pattern_error(input, {:bm, reference_multi}))
    IO.inspect(pattern_error(input, {:ac, reference}))
  end

  defp compile_error(pattern) do
    _ = :binary.compile_pattern(pattern)
    :accepted
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp pattern_error(input, pattern) do
    _ = :binary.match(input, pattern)
    :accepted
  rescue
    error in ArgumentError -> Exception.message(error)
  end
end
