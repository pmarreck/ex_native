defmodule NativeListDirectoryContract do
  def main do
    for path <- [
          "with-entries",
          "empty",
          "link",
          "broken",
          "with-entries/leaf",
          "with-entries/leaf/",
          "missing",
          <<255>>,
          <<0>>,
          ""
        ] do
      IO.inspect(ordered(:file.list_dir(path)), charlists: :as_lists)
      IO.inspect(ordered(File.ls(path)))
    end

    IO.inspect(ordered(File.ls()))
    IO.inspect(ordered(File.ls(["with", [?-], "entries"])))
  end

  defp ordered({:ok, entries}), do: {:ok, Enum.sort(entries)}
  defp ordered({:error, _} = error), do: error
end
