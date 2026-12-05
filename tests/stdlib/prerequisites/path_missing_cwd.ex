defmodule NativePathMissingCwd do
  def main do
    [directory] = System.argv()
    :ok = :file.set_cwd(directory)
    :ok = :file.del_dir(directory)
    IO.inspect({:get_cwd, :file.get_cwd()})
    IO.inspect({:relative, Path.relative_to_cwd(["some/", [233], "/../leaf"])})
    IO.inspect({:forced, Path.relative_to_cwd("/another/../leaf", force: true)})
    IO.puts("complete")
  end
end
