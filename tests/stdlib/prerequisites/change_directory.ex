defmodule NativeChangeDirectoryContract do
  def main do
    initial = File.cwd!()
    IO.inspect(:file.set_cwd("café"))
    IO.inspect(File.read("marker"))
    IO.inspect(:file.set_cwd(".."))
    IO.inspect(File.cwd!() === initial)
    IO.inspect(:file.set_cwd(<<"bad", 0, "name">>))
    IO.inspect(:file.set_cwd("café/marker"))
    IO.inspect(File.cd(["absent/", "dir"]))
    IO.inspect(File.cd(["ca", [?f, ?é]]))
    IO.inspect(File.read!("marker"))
    IO.inspect(File.cd!(".."))
    IO.inspect(File.cd!(["café"], fn -> File.read!("marker") end))
    IO.inspect(File.cwd!() === initial)
    run_failing_callback()
    IO.inspect(File.cwd!() === initial)
    invalid_directory(["café/", "absent"])
    IO.inspect(File.cwd!() === initial)
  end

  defp run_failing_callback do
    :ok =
      File.cd!("café", fn ->
        :erlang.error(RuntimeError.exception("expected callback failure"))
      end)
  rescue
    error in RuntimeError -> IO.puts(Exception.message(error))
  end

  defp invalid_directory(path) do
    IO.inspect(File.cd!(path))
  rescue
    error in File.Error ->
      IO.inspect({error.reason, error.action, error.path, Exception.message(error)})
  end
end
