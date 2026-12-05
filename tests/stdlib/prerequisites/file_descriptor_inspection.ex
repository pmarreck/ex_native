defmodule FileDescriptorInspection do
  def main do
    :ok = File.write("bytes", "abc")
    {:ok, binary} = :file.open("bytes", [:raw, :binary])
    {:ok, chars} = :file.open("bytes", [:raw])
    binary_text = render(binary)
    chars_text = render(chars)
    :ok = :file.close(binary)
    :ok = :file.close(chars)
    ^binary_text = render(binary)
    ^chars_text = render(chars)
    IO.puts(binary_text)
    IO.puts(chars_text)
    IO.puts(Kernel.inspect(chars, limit: 2))
    IO.puts("completed")
  end

  defp render(descriptor), do: Kernel.inspect(descriptor, pretty: false, limit: :infinity)
end
