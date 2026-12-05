defmodule NativePathArgumentReasons do
  def main do
    record(:relative, caught(fn -> Path.relative([47, 97, :invalid]) end))
    record(:left, caught(fn -> Path.join([97, :invalid], "leaf") end))
    record(:right, caught(fn -> Path.join("base", [47, 97, :invalid]) end))
    record(:single, caught(fn -> Path.join([[97, :invalid]]) end))
    record(:later_part, caught(fn -> Path.join(["a", ["b"], "c", [47, 97, :invalid]]) end))
    record(:nested_characters, caught(fn -> Path.relative([47, [97, 98], :invalid]) end))
    record(:keyword, caught(fn -> Path.relative([47, {:foo, [97, 98]}, {:bar, 123}]) end))
    record(:improper, caught(fn -> Path.relative([47, 97 | :invalid]) end))
    record(:nested_improper, caught(fn -> Path.relative([47, [97 | :invalid]]) end))
    record(:bad_prefix, caught(fn -> Path.relative([[47 | "/"]]) end))
    record(:unicode_first, caught(fn -> Path.relative([47, <<97, 255>>, :invalid]) end))
    record(:argument_first, caught(fn -> Path.relative([47, :invalid, <<97, 255>>]) end))

    for count <- [55, 199, 200, 201] do
      long = :lists.append(:lists.duplicate(count, 97), [:invalid])
      record(:inspection_limit, caught(fn -> Path.relative([47 | long]) end))
    end

    record(:rescue, rescued([47, 97, :invalid]))
    IO.inspect({:type_only, Path.type([47, 97, :invalid])})
    components()
    IO.puts("complete")
  end

  defp components do
    path = [?/, [?f, "ó"] | "/leaf.ex"]
    suffix = [?. | "ex"]

    record(:basename_component, caught(fn -> Path.basename(path) end))
    record(:basename_suffix, caught(fn -> Path.basename(path, suffix) end))
    record(:dirname_component, caught(fn -> Path.dirname(path) end))
    record(:extension_component, caught(fn -> Path.extname(path) end))
    record(:rootname_component, caught(fn -> Path.rootname(path) end))
    record(:rootname_suffix, caught(fn -> Path.rootname(path, suffix) end))
    record(:split_component, caught(fn -> Path.split(path) end))

    record(:invalid_basename, caught(fn -> Path.basename([47, 97, :invalid]) end))
    record(:invalid_suffix, caught(fn -> Path.basename("leaf.ex", [46, :invalid]) end))
    record(:unicode_rootname, caught(fn -> Path.rootname([47, 97 | <<255>>], ".ex") end))
    record(:invalid_split, caught(fn -> Path.split([47, 97 | :invalid]) end))
    record(:source_evaluation, caught(fn -> Path.basename(traced_path(), traced_suffix()) end))
  end

  defp traced_path do
    IO.puts("evaluated path")
    [47, <<97, 255>>]
  end

  defp traced_suffix do
    IO.puts("evaluated suffix")
    [46, :invalid]
  end

  def bare do
    :argument = bare_reason()
  end

  defp bare_reason do
    _ = Path.relative([47, 97, :invalid])
    :success
  catch
    :error, %ArgumentError{message: message} ->
      case String.ends_with?(message, "[97, :invalid]\n") do
        true -> :argument
        false -> :wrong_message
      end
  end

  defp caught(body) do
    {:ok, body.()}
  catch
    :error, %ArgumentError{message: message} ->
      {:argument, message}

    :error, %UnicodeConversionError{encoded: encoded, message: message} ->
      {:unicode, encoded, message}

    :error, :badarg ->
      :badarg
  end

  defp rescued(path) do
    {:ok, Path.relative(path)}
  rescue
    error in ArgumentError -> {:argument, error.message}
  end

  defp record(label, {:argument, message}) do
    IO.puts(
      :erlang.iolist_to_binary([Atom.to_string(label), " argument ", :binary.encode_hex(message)])
    )
  end

  defp record(label, result), do: IO.inspect({label, result})
end
