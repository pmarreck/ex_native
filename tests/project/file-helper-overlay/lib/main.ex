defmodule FileHelperOverlay do
  def main do
    error = %File.CopyError{
      action: "copy",
      reason: :enoent,
      source: "from",
      destination: "to",
      on: ""
    }

    IO.puts(File.CopyError.message(error))
  end
end
