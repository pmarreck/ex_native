defmodule RawFileAliasControl do
  def main do
    IO.inspect(handle(:file.open("missing", [:raw, :binary])))
    :ok = File.write("present", "file contents")
    IO.inspect(handle(:file.open("present", [:raw, :binary])))
  end

  defp handle(result) do
    case result do
      {:ok, file} -> :file.close(file)
      {:error, _} = error -> error
    end
  end
end
