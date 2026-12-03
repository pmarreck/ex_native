defmodule NativeCopyFileContract do
  def main do
    IO.inspect(:file.copy("source", "raw"))
    IO.inspect(File.read("raw"))
    IO.inspect(:file.copy("source", "raw", 2))
    IO.inspect(File.read("raw"))
    IO.inspect(:file.copy("source", "raw", 0))
    IO.inspect(File.read("raw"))
    IO.inspect(:file.copy("source", "raw", 0x1000000000000000000000000))
    IO.inspect(:file.copy("source", "raw", :unbounded))
    IO.inspect(:file.copy("source", "raw", -1))
    IO.inspect(:file.copy("source", "raw", 3.5))
    IO.inspect(File.read("raw"))
    IO.inspect(:file.copy("directory", "new"))
    IO.inspect(File.exists?("new"))
    IO.inspect(:file.copy("source", "directory"))
    IO.inspect(:file.copy("missing", "raw"))
    IO.inspect(File.read("raw"))
    IO.inspect(:file.copy("source", "missing/child"))
    IO.inspect(:file.copy("same", "same"))
    IO.inspect(File.read("same"))

    IO.inspect(File.copy(["so", [?u, ?r, ?c, ?e]], ["café/", "all"]))
    IO.inspect(File.copy("source", ["café/", "partial"], 3))
    IO.inspect(File.copy!("source", "bang"))
    IO.inspect(File.copy!("source", "bang-partial", 4))
    IO.inspect(File.read("bang-partial"))
    copy_failure(["café/", "missing"], ["café/", "failed"])
  end

  def bare do
    {:ok, 7} = :file.copy("source", "bare")
  end

  defp copy_failure(source, destination) do
    IO.inspect(File.copy!(source, destination))
  rescue
    error in File.CopyError ->
      IO.inspect({error.reason, error.action, error.source, error.destination, Exception.message(error)})
  end
end
