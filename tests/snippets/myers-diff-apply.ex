defmodule MyersDiff do

  def diff(str1, str2) do
    String.myers_difference(str1, str2)
    |> Enum.map(fn {key, val} ->
      case key do
        :eq  -> {:s, String.length(val)}
        :del -> {:d, String.length(val)}
        :ins -> {:i, val}
      end
    end)
  end

  def apply(str, transform) when is_binary(str) and is_list(transform) do
    do_apply("", str, transform)
  end

  defp do_apply(out_str, "", []), do: out_str
  defp do_apply(out_str, in_str, [{:s, 0} | rest]), do: do_apply(out_str, in_str, rest)
  defp do_apply(out_str, in_str, [{:s, skip_num} | rest]) when skip_num > 0 do
    # <<_skip_num :: utf8-size(skip_num), rest>> = in_str
    # Above errors with ** (CompileError) iex:2: size and unit are not supported on utf types :(
    <<char :: utf8, rest_in :: binary>> = in_str
    out_str = <<out_str :: binary, char :: utf8>>
    do_apply(out_str, rest_in, [{:s, (skip_num - 1)} | rest])
  end

  defp do_apply(out_str, in_str, [{:i, insertion} | rest]) when is_binary(insertion) do
    do_apply(out_str <> insertion, in_str, rest)
  end

  defp do_apply(out_str, in_str, [{:d, 0} | rest]), do: do_apply(out_str, in_str, rest)
  defp do_apply(out_str, in_str, [{:d, delete_num} | rest]) when delete_num > 0 do
    <<_char :: utf8, rest_in :: binary>> = in_str
    do_apply(out_str, rest_in, [{:d, (delete_num - 1)} | rest])
  end


end

defmodule NativeMyersApply do
  def main do
    case System.argv() do
      ["roundtrip", left, right] ->
        step = MyersDiff.diff(left, right)
        IO.puts(inspect(step))
        IO.puts(MyersDiff.apply(left, step))

      ["skip"] ->
        IO.puts(MyersDiff.apply("nothing", [s: 7]))

      ["insert"] ->
        IO.puts(MyersDiff.apply("nothing", [s: 7, i: "man"]))

      ["ascii"] ->
        IO.puts(MyersDiff.apply("this is a test", [s: 8, d: 3, i: "T", s: 3, i: "!"]))

      ["utf8", word] ->
        IO.puts(MyersDiff.apply(word <> "é🙂a", [s: String.length(word), d: 1, s: 1, i: "λ", d: 1]))

      ["empty"] ->
        IO.puts(MyersDiff.apply("", []))

      ["short-input"] ->
        try do
          IO.puts(MyersDiff.apply("é", [s: 1, d: 1]))
        rescue
          MatchError -> IO.puts("match error")
        end

      ["short-script"] ->
        try do
          IO.puts(MyersDiff.apply("this is test", [s: 4]))
        rescue
          FunctionClauseError -> IO.puts("function clause error")
        end
    end
  end
end

defmodule NativeStringMyers do
  def main do
    emit(System.argv())
    IO.puts(inspect(String.myers_difference(<<255, 101, 204, 129>>, <<0, 255, 195, 169>>)))
  end

  defp emit([]), do: :ok

  defp emit([left, right | rest]) do
    IO.puts(inspect(String.myers_difference(left, right)))
    emit(rest)
  end
end
