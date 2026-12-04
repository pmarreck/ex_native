defmodule NativeBinaryInputContract do
  def main do
    IO.inspect({:empty, :file.read(:standard_io, 0)}, binaries: :as_binaries)
    IO.inspect({:raw_byte, :file.read(:standard_io, 1)}, binaries: :as_binaries)
    IO.inspect({:public_line, IO.binread(:line)}, binaries: :as_binaries)
    IO.inspect({:raw_line, :file.read_line(:standard_io)}, binaries: :as_binaries)
    IO.inspect({:public_count, IO.binread(:stdio, 2)}, binaries: :as_binaries)
    IO.inspect({:remainder, IO.binread(:stdio, :eof)}, binaries: :as_binaries)
    IO.inspect({:eof, IO.binread(:eof)})
    IO.inspect({:eof_zero, :file.read(:standard_io, 0)})
    IO.inspect({:negative_raw_count, :file.read(:standard_io, -1)})
    IO.inspect({:unknown_device, :file.read_line(:exnative_binary_input_missing)})
    IO.inspect({:stderr_line, :file.read_line(:standard_error)})
    IO.inspect({:stderr_count, IO.binread(:stderr, 2)})
  end

  def untranslatable_chunk do
    IO.inspect(:io.get_chars("", 2), binaries: :as_binaries)
    IO.inspect(:file.read(:standard_io, 1))
    IO.inspect(:io.get_line(""))
  end

  def untranslatable_line do
    IO.inspect(IO.binread(:line))
    IO.inspect(:io.get_line(""))
  end
end
