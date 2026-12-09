# The Config functions that build natively, from ExNative's own Config,
# compared with BEAM's output (flake check stdlibNative). Outside a
# configuration file, config/2,3, read_config/1, config_env/0 and
# config_target/0 (__env__!/0, __target__!/0) and import_config/1
# (__import__!/1) raise; Config.Reader evaluates the files on BEAM when
# ExNative loads a project, and the BEAM differential covers that.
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

    try do
      Config.read_config(:app)
    rescue
      error in RuntimeError -> IO.puts(Exception.message(error))
    end

    try do
      Config.__env__!()
    rescue
      error in RuntimeError -> IO.puts(Exception.message(error))
    end

    try do
      Config.__target__!()
    rescue
      error in RuntimeError -> IO.puts(Exception.message(error))
    end

    # The file is read first: a missing one raises File.Error, and a
    # readable one then finds no configuration to import into.
    try do
      Config.__import__!("/nonexistent/native-config.exs")
    rescue
      error in File.Error -> IO.puts(Exception.message(error))
    end

    try do
      Config.__import__!("/dev/null")
    rescue
      error in RuntimeError -> IO.puts(Exception.message(error))
    end
  end
end
