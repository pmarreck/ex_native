defmodule NativeReadFileContract do
  def main do
    for path <- [
          "bytes",
          "link",
          "broken",
          "empty-dir",
          "bytes/child",
          "bytes/",
          "missing",
          "loop/self",
          "café/fixture",
          <<98, 121, 116, 101, 115, 0, 120>>,
          <<255, 0>>,
          <<255>>,
          ""
        ] do
      IO.inspect(:file.read_file(path))
      IO.inspect(File.read(path))

      for options <- [[], [:raw], [:unknown], [:unknown, :raw]] do
        IO.inspect({:file.read_file(path, options), File.read(path, options)})
      end
    end

    IO.inspect(File.read(["café", ["/", [?f, ?i], "xture"]]))
    IO.inspect(File.read([?b, ?y, ?t, ?e, ?s], [:raw]))
    IO.inspect(File.read("bytes", read_options()))
  end

  defp read_options do
    IO.puts("evaluated options")
    [:raw]
  end
end
