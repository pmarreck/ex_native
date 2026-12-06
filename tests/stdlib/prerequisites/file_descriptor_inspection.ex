defmodule FileDescriptorInspection do
  def main do
    :ok = File.write("bytes", "abc")
    {:ok, binary} = :file.open("bytes", [:raw, :binary])
    {:ok, chars} = :file.open("bytes", [:raw])
    {:ok, buffered} = :file.open("bytes", [:raw, :binary, :read_ahead])
    binary_text = render(binary)
    chars_text = render(chars)
    :ok = :file.close(binary)
    :ok = :file.close(chars)
    :ok = :file.close(buffered)
    ^binary_text = render(binary)
    ^chars_text = render(chars)
    IO.puts(binary_text)
    IO.puts(chars_text)
    IO.puts(render(buffered))
    IO.puts(Kernel.inspect(chars, limit: 2))
    IO.puts("completed")
  end

  defp render(descriptor), do: Kernel.inspect(descriptor, pretty: false, limit: :infinity)
end
