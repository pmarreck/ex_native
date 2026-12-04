defmodule NativeStandardInputContract do
  def main do
    IO.inspect({:zero, :io.get_chars("zero> ", 0)})
    IO.inspect({:unicode, :io.get_chars(:standard_io, [0x03B1, ?\s], 2)})
    IO.inspect({:first, IO.getn("first> ")})
    IO.inspect({:second, IO.getn(:stdio, [?s, ?e, ?c, ?o, ?n, ?d, ?>, ?\s])})
    IO.inspect({:line_end, :io.get_line("")})
    IO.inspect({:line, IO.gets(:stdio, "line> ")})
    IO.inspect({:count, IO.getn("count> ", 2)})
    IO.inspect({:rest, IO.getn(:stdio, "rest> ", :eof)})
    IO.inspect({:eof, IO.gets("eof> ")})
    IO.inspect({:eof_zero, :io.get_chars(:standard_io, "eof zero> ", 0)})
    IO.inspect({:raw_missing, :io.get_chars(:exnative_input_missing, "", 1)})
    IO.inspect({:raw_stderr, :io.get_line(:standard_error, "error> ")})
    IO.inspect({:public_stderr, IO.getn(:stderr, "error> ", 1)})
  end

  def malformed do
    IO.inspect(:io.get_chars("chars> ", 1), binaries: :as_binaries)
    IO.inspect(:io.get_line(:standard_io, "line> "), binaries: :as_binaries)
    IO.inspect(:io.get_line("eof> "))
  end

  def buffer_boundary do
    data = :io.get_chars("", 1024)

    case data do
      binary when is_binary(binary) ->
        IO.inspect({byte_size(binary), String.ends_with?(binary, "🧪")})
    end

    IO.inspect(:io.get_line(""))
    IO.inspect(:io.get_line(""))
  end

  def public_reads do
    IO.inspect({:zero, IO.read(0)})
    IO.inspect({:one, IO.read(1)})
    IO.inspect({:two, IO.read(:stdio, 2)})
    IO.inspect({:crlf, IO.read(:line)})
    IO.inspect({:line, IO.read(:standard_io, :line)})
    IO.inspect({:end_of_file, IO.read(:eof)})
    IO.inspect({:line_eof, IO.read(:line)})
    IO.inspect({:count_eof, IO.read(:stdio, 0)})
    IO.inspect({:unknown_device, IO.read(:exnative_text_input_missing, 1)})
    IO.inspect({:stderr_line, IO.read(:stderr, :line)})
    IO.inspect({:stderr_count, IO.read(:stderr, 2)})
    IO.inspect(IO.iodata_empty?([[<<>>], [], [<<>> | <<>>]]))
    IO.inspect(IO.iodata_empty?([[] | <<1>>]))
    IO.inspect(IO.iodata_empty?([[], 0 | <<>>]))
    IO.inspect(IO.iodata_empty?(<<1::1>>))
    IO.inspect(IO.iodata_empty?(:invalid))
  end

  def actors do
    parent = self()

    spawn(fn ->
      send(parent, :reading)
      data = IO.gets("input requested\n")
      send(parent, {:read, data})
    end)

    receive do
      :reading -> IO.puts("scheduler available")
    end

    receive do
      {:read, data} -> IO.inspect(data)
    end
  end
end
