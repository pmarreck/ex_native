defmodule NativeFilenameContract do
  def join_only, do: Path.join(["first", "second"])

  def main do
    IO.inspect(:os.type())
    fragments = ["", "/", "//", ".", "..", ".git", "a", "b.ex", "\\", "C:"]

    for prefix <- fragments, suffix <- fragments do
      path = <<prefix::binary, suffix::binary>>
      filename_parts(path)
      IO.inspect({:filename.basename(path, suffix), :filename.rootname(path, suffix)})
    end

    filename_parts("/dir.name/base.")
    filename_parts("/foo/./bar/../")
    filename_parts("/foo///bar/")
    filename_parts("C:/work//report.txt")
    filename_parts("C:\\work\\report.txt")
    path_type_parts("1:/nonletter")
    path_type_parts("/\\server/share")
    filename_parts("\\server\\share")
    filename_parts(<<255, 47, 255, 46, 101, 120>>)
    filename_parts(<<97, 0, 98, 46, 120>>)
    IO.inspect({:filename.basename("a/foo.ex/", ".ex/"), :filename.rootname("a/foo.ex/", ".ex/")})

    path = ["/var/", [?c, ?a, ?f, 233], ["//leaf.txt"]]
    IO.inspect({Path.basename(path), Path.basename(path, [?., ?t, ?x, ?t])})
    IO.inspect({Path.dirname(path), Path.extname(path), Path.rootname(path)})
    IO.inspect({Path.rootname(path, ".txt"), Path.split(path)})
    IO.inspect(Path.basename(<<255, 47, 254>>))
    join_paths(fragments)
  end

  defp join_paths(fragments) do
    fragments = fragments ++ ["/./", "a/.", "a/../", "c:\\", "/\\server", "\\/server", "//server"]

    for left <- fragments, right <- fragments do
      IO.inspect({:filename.join(left, right), Path.join(left, right)})
    end

    for paths <- [["/", "var//", "./one"], ["first/."], ["a", "C:usr", "foo"], ["a/", "/b//"]] do
      IO.inspect({:filename.join(paths), Path.join(paths)})
    end

    IO.inspect(Path.join(["foo", [?ç]], "/bar"))
    IO.inspect({:filename.join(<<255, 0>>, "leaf"), Path.join(<<255, 0>>, "leaf")})
    IO.inspect({empty_join(:filename), empty_join(Path)})
  end

  defp empty_join(module) do
    apply(module, :join, [[]])
  rescue
    exception in FunctionClauseError -> Exception.message(exception)
  end

  defp filename_parts(path) do
    IO.inspect(
      {:filename.basename(path), :filename.dirname(path), :filename.extension(path),
       :filename.rootname(path), :filename.split(path)}
    )

    path_type_parts(path)
  end

  defp path_type_parts(path) do
    IO.inspect({:filename.pathtype(path), Path.type(path), Path.relative(path)})
  end
end
