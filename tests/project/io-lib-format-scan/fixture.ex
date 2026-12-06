defmodule NativeErlangFormatScan do
  def main do
    show(:empty, "", [])
    show(:literal, "literal ~~ ~n", [])
    show(:string, "~ts/~s", ["🧪", "alpha"])
    show(:width, [?~, ?-, ?6, ?., ?2, ?f], [1.25])
    show(:dynamic, "~*.*.*s", [-8, 4, ?_, "alpha"])
    show(:empty_precision, "~6..0B", [7])
    show(:term, "~tp ~lw", [%{code: 3}, [97, 98]])
    show(:modifiers, "~ktKlP", [:reversed, [:ok], 2])
    show(:two_args, "~W ~x ~X", [{:ok, :ready}, 1, 7, [?$], 12, [?#]])
    show(:numbers, "~e ~f ~g ~b ~B ~+ ~#", [1.2, 2.3, 3.4, 10, 11, 12, 13])
    show(:atom_format, :"~tc", [0x1F600])
    show(:ignored, "x~iy", [%{ignored: true}])
    show(:raw_binary, <<255, ?~, ?n>>, [])
    show(:negative_star, "~-*B", [-6, 11])
    show(:padding_without_args, "~..*n", [])
    show(:literal_term, [:literal, 32, 9731], [])
    show(:bad_format, 17, [])
    show(:bad_width, "~*B", [:bad, 8])
    show(:missing_argument, "~ts", [])
    show(:extra_argument, "plain", [10])
    show(:invalid_control, "~_", [])
    show(:incomplete_control, "trailing ~", [])
    show(:invalid_arguments, "~n", :bad)
    IO.puts("completed")
  end

  defp show(label, format, arguments) do
    try do
      result = :io_lib.scan_format(format, arguments)
      IO.inspect({label, result}, limit: :infinity, custom_options: [sort_maps: true])
    catch
      :error, :badarg -> IO.inspect({label, :badarg})
    end
  end
end
