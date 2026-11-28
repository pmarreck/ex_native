# The Config functions that build natively, from ExNative's own Config,
# compared with BEAM's output (flake check stdlibNative). Outside a
# configuration file, config/2,3 raise; Config.Reader evaluates the files on
# BEAM when ExNative loads a project, and the BEAM differential covers that.
defmodule NativeStdlibConfig do
  def main do
    IO.inspect(Config.__merge__([app: [a: 1, nested: [x: 1]]], [app: [b: 2, nested: [y: 2]]]))

    try do
      Config.config(:app, key: 1)
    rescue
      error in RuntimeError -> IO.puts(Exception.message(error))
    end

    try do
      Config.config(:app, Key, value: 1)
    rescue
      error in RuntimeError -> IO.puts(Exception.message(error))
    end
  end
end
