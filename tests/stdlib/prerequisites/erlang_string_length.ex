defmodule NativeErlangStringLengthContract do
  def main do
    samples = [
      "",
      "plain ASCII",
      "ß↑e̊🇦🇿",
      "🇦🇿🇦z",
      "한z",
      "\u0600àz",
      "क्‍षz",
      "👾\u0903\u200D👾",
      "\r\nz",
      "long ASCII prefix\r\ne̊",
      <<"letters", 255>>,
      <<255, ?z>>,
      <<"à", 255, ?z>>,
      <<"👾", 255>>,
      <<"👾\u200D", 255>>,
      <<"\r", 255>>,
      <<226, 130>>,
      <<224, 128, 128, ?z>>,
      <<237, 160, 128>>
    ]

    for bytes <- samples do
      observe(:binary, bytes)

      for offset <- %Range{first: 0, last: byte_size(bytes), step: 1} do
        <<first::binary-size(^offset), rest::binary>> = bytes
        observe(:nested, [[first], [[], [rest]]])
        observe(:mixed, [[first, rest], [97, 98], ["end"]])
      end
    end

    observe(:latin1_before_nested, [65, [66, 67], ["tail"]])
    observe(:latin1_before_empties, [65, [[], [[]]]])
    observe(:integer_clusters, [0xDF, 0x2191, ?e, 0x030A, 0x1F1E6, 0x1F1FF])
    observe(:negative_integer, [[[-1]], "tail"])
    observe(:surrogate_integer, [[[0xD800]], "tail"])
    observe(:long_ascii, :binary.copy("abc", 10000))
    observe(:long_clusters, :binary.copy("à", 10000))
    IO.puts(rescued([<<"a", 255>>, ["z"]]))

    [mode] = System.argv()

    mixed =
      case mode do
        "binary" -> "suffix e̊"
        _ -> [[?a], [0x0300], ["tail"]]
      end

    observe(:dynamic, mixed)
    IO.puts("complete")
  end

  def bare do
    2 = :string.length([["a"], [0x0300], "z"])
  end

  defp observe(label, data) do
    IO.puts(
      inspect({label, result(data)},
        charlists: :as_lists,
        binaries: :as_binaries,
        limit: :infinity
      )
    )
  end

  defp result(data) do
    {:ok, :string.length(data)}
  catch
    :error, reason -> {:error, reason}
  end

  defp rescued(data) do
    _ = :string.length(data)
    "unexpected success"
  rescue
    error in ArgumentError -> error.message
  end
end
