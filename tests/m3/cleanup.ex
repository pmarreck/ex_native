defmodule NativeCleanup do
  def main do
    mode = List.first(System.argv(), "ok")

    result =
      try do
        IO.puts("body")
        :ready = if mode === "body-error" or mode === "both", do: :body_failed, else: :ready
        "returned"
      after
        IO.puts("cleanup")
        :clean = if mode === "cleanup-error" or mode === "both", do: :cleanup_failed, else: :clean
      end

    IO.puts(result)
  end
end
