defmodule NativeStringSplitterContract do
  def main do
    IO.inspect(Enum.to_list(String.splitter("a,b,c", ",")))
    IO.inspect(Enum.to_list(String.splitter(" a b  c ", " ", trim: true)))
    IO.inspect(Enum.to_list(String.splitter("", ",")))
    IO.inspect(Enum.to_list(String.splitter("", [], trim: true)))
    IO.inspect(Enum.to_list(String.splitter("abc", [])))
    IO.inspect(Enum.to_list(String.splitter("", "")))
    IO.inspect(Enum.to_list(String.splitter("e\u0301😀", "", trim: true)))
    IO.inspect(Enum.to_list(String.splitter("e\u0301😀", "")))

    compiled = :binary.compile_pattern(["::", ","])
    IO.inspect(Enum.take(String.splitter("::a,b::c", compiled, trim: true, parts: 1), 2))

    invalid_suffix = <<"ab👩", 255>>
    IO.inspect(Enum.take(String.splitter(invalid_suffix, ""), 3))
    caught(fn -> Enum.to_list(String.splitter(invalid_suffix, "")) end)
    caught(fn -> String.splitter("a", [""]) end)

    stream = String.splitter("left,middle,right", ",")
    reducer = fn piece, collected -> {:suspend, [piece | collected]} end
    {:suspended, first, resume} = Enumerable.reduce(stream, {:cont, []}, reducer)
    IO.inspect(first)
    {:suspended, second, resume} = resume.({:cont, first})
    IO.inspect(second)
    {:halted, final} = resume.({:halt, second})
    IO.inspect({:halted, final})
  end

  def selected_pattern do
    [mode] = System.argv()

    pattern = case mode do
      "graphemes" -> ""
      "list" -> [",", "::"]
      "compiled" -> :binary.compile_pattern([",", "::"])
      _ -> ","
    end

    IO.inspect(Enum.take(String.splitter("a,b::c", pattern, trim: true), 2))
  end

  defp caught(operation) do
    operation.()
    IO.inspect(:returned)
  catch
    :error, :badarg -> IO.inspect({:error, :badarg})
  end
end
