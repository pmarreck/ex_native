defmodule NativePathAbsnameContract do
  def main do
    binaries()
    roots()
    public_lazy()
    charlists()
    long_filename()
    IO.puts("complete")
  end

  defp binaries do
    for name <- ["", ".", "..", "../x", "./leaf//dir/.", "dir//./file/", "/root//leaf/../",
                 "//root//nested/", <<97, 0, 98>>, <<255, 47, 254>>, "café/日"],
        base <- ["", ".", "/", "base//last/.", "/base/../leaf/"] do
      IO.inspect({:binary_base, name, base, Path.absname(name, base), :filename.absname(name, base)})
    end
  end

  defp roots do
    for name <- ["", ".", "../file/", "/root//./leaf/", "café/日本"] do
      IO.inspect({:current_directory, name, Path.absname(name), :filename.absname(name)})
    end
  end

  defp public_lazy do
    base = fn ->
      IO.puts("base function called")
      ["base/", [233]]
    end

    IO.inspect({:lazy_relative, Path.absname("file", base)})
    IO.inspect({:lazy_absolute, Path.absname(File.cwd!(), base)})
    IO.inspect({:path_chardata, Path.absname(["dir/", [233]], ["top", [47, 46]])})
  end

  defp charlists do
    for {name, base} <- [
          {[102, 111, 111], [47, 117, 115, 114]},
          {[46, 46, 47, 233], [47, 112, 97, 116, 104]},
          {[47, 116, 111, 112, 47, 46, 47, 115, 117, 102], [46]},
          {[], [47, 117, 115, 114]},
          {[46], []}
        ] do
      IO.inspect({:charlist_base, name, base, :filename.absname(name, base)})
    end

    IO.inspect({:charlist_cwd, :filename.absname([46, 46, 47, 233])})
    IO.inspect({:mixed_relative, :filename.absname([233, 47, 46], "/basedir")})
    IO.inspect({:mixed_base, :filename.absname("piece", [47, 233])})
    IO.inspect({:atom_name, :filename.absname(:leaf, [47, 118, 97, 114])})
    IO.inspect({:nested_atom, :filename.absname([[47, 101, 114, 108], :"ang/s", [114, 99]], [47])})
    IO.inspect({:nested_atom_mixed, :filename.absname([:bad, [47], :ok], "/base")})
    IO.inspect({:atom_tail, :filename.absname([[47, 110] | :ame], [47, 100])})
    IO.inspect({:absolute_atom, :filename.absname(:"/root", "/base")})
    IO.inspect({:mixed_relative_atom, :filename.absname(:root, "/base")})
  end

  defp long_filename do
    name = List.duplicate(120, 250_000)
    expected = :erlang.iolist_to_binary(["/base/", :binary.copy("x", 250_000)])
    IO.inspect({:long_filename, :filename.absname(name, "/base") == expected})
  end
end
