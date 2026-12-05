defmodule NativeSafeRelativePathContract do
  def main do
    [base] = System.argv()

    for path <- [
          "", ".", "./", "a/..", "a/./b/../c", "a///.//b/", "é/日",
          "../missing", "a/../..", "/outside", "C:volume", "C:/volume",
          "\\separators", "a/b:entry", "a/../x", "inside/file", "inside",
          "inside/..", "missing_target/file", "above/file", "absolute/file",
          "loop_left", "loop_left/../file", "here/here/file", "chain/here/file",
          "nested/up/file", "nested/up/../file", "nested/root/name", "ordinary/x",
          <<"odd", 0, "end">>, <<255>>, "inside/../here"
        ] do
      print({path, result(fn -> :filelib.safe_relative_path(path, base) end),
             Path.safe_relative(path, base)})

      case String.valid?(path) do
        true ->
          list = String.to_charlist(path)
          print({:list, result(fn -> :filelib.safe_relative_path(list, base) end),
                 Path.safe_relative(list, String.to_charlist(base))})

        false -> :ok
      end
    end

    print({:raw_shape, :filelib.safe_relative_path(:inside, base)})
    print({:raw_shape, :filelib.safe_relative_path([[:inside], [47, 102, 105, 108, 101]], base)})
    print({:raw_shape, :filelib.safe_relative_path([[97], 47, [98]], base)})
    print({:raw_shape, result(fn -> :filelib.safe_relative_path(["a", "/b"], base) end)})
    print({:raw_shape, result(fn -> :filelib.safe_relative_path(42, base) end)})
    print({:cwd_shape, :filelib.safe_relative_path("inside", "")})
    print({:cwd_shape, :filelib.safe_relative_path("inside", [])})
    print({:cwd_shape, :filelib.safe_relative_path("inside", :.)})
    print({:cwd_shape, result(fn -> :filelib.safe_relative_path("inside", 42) end)})
    print({:cwd_shape, result(fn -> :filelib.safe_relative_path("inside", ["."]) end)})
    print({:cwd_shape, :filelib.safe_relative_path("", 42)})
    print({:cwd_shape, :filelib.safe_relative_path("..", 42)})
    print({:surrogate, result(fn -> :filelib.safe_relative_path([0xD800], base) end)})
    print({:surrogate, :filelib.safe_relative_path([0xD800], [46])})
    print({:public_chardata, Path.safe_relative([["inside"], [47], "file"], base)})
    print({:public_invalid, malformed_public_path(base)})
    print({:default, Path.safe_relative("here/file"), Path.safe_relative("ordinary/future")})
    print({:legacy, :erlang.apply(Path, :safe_relative_to, ["inside/file", base])})
    IO.puts("complete")
  end

  def bare do
    [] = :filelib.safe_relative_path("name/..", ".")
    :ok
  end

  defp malformed_public_path(base) do
    Path.safe_relative([0xD800], base)
  rescue
    UnicodeConversionError -> :unicode_conversion_error
  end

  defp result(function) do
    {:return, function.()}
  catch
    :error, reason -> {:error, reason}
  end

  defp print(result), do: IO.inspect(result, charlists: :as_lists, binaries: :as_binaries)
end
