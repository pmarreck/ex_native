defmodule NativeFilenameContract do
  def main do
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
    filename_parts("\\server\\share")
    filename_parts(<<255, 47, 255, 46, 101, 120>>)
    filename_parts(<<97, 0, 98, 46, 120>>)
    IO.inspect({:filename.basename("a/foo.ex/", ".ex/"), :filename.rootname("a/foo.ex/", ".ex/")})

    path = ["/var/", [?c, ?a, ?f, 233], ["//leaf.txt"]]
    IO.inspect({Path.basename(path), Path.basename(path, [?., ?t, ?x, ?t])})
    IO.inspect({Path.dirname(path), Path.extname(path), Path.rootname(path)})
    IO.inspect({Path.rootname(path, ".txt"), Path.split(path)})
    IO.inspect(Path.basename(<<255, 47, 254>>))
  end

  defp filename_parts(path) do
    IO.inspect(
      {:filename.basename(path), :filename.dirname(path), :filename.extension(path),
       :filename.rootname(path), :filename.split(path)}
    )
  end
end
