defmodule NativeRenameFileContract do
  def main do
    IO.inspect(:file.rename("missing", "destination"))
    IO.inspect(:file.rename(<<"source", 0, "extra">>, "impossible"))
    IO.inspect(:file.rename("source", "full-directory"))
    IO.inspect(:file.rename("full-directory", "destination"))
    IO.inspect(:file.rename("unmoved-directory", "full-directory"))
    IO.inspect(:file.rename("full-directory", "directory/child"))
    IO.inspect(:file.rename("directory/child", "directory/child/descendant"))
    IO.inspect(File.read("directory/child/leaf"))
    IO.inspect(:file.rename("source", "destination"))
    IO.inspect(File.exists?("source"))
    IO.inspect(File.read("destination"))
    IO.inspect(:file.rename("destination", "destination"))
    IO.inspect(File.rename(["dest", "ination"], ["café/", "done"]))
    IO.inspect(File.rename!(["café/", "done"], "renamed"))
    IO.inspect(File.read("renamed"))
    rename_failure(["café/", "missing"], ["café/", "new"])
  end

  def bare do
    :ok = :file.rename("source", "bare")
  end

  defp rename_failure(source, destination) do
    IO.inspect(File.rename!(source, destination))
  rescue
    error in File.RenameError ->
      IO.inspect({error.reason, error.action, error.source, error.destination, Exception.message(error)})
  end
end
