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

  def else_result do
    mode = List.first(System.argv(), "ok")
    label = "outer"

    result =
      try do
        label = "body"
        IO.puts(label)
        :ready = if mode === "body-error", do: :body_failed, else: :ready
        if mode === "else-error", do: {:wrong, label}, else: {:ok, label}
      else
        {:ok, value} ->
          IO.puts("else")
          IO.puts(label)
          value
      after
        IO.puts("cleanup")
      end

    IO.puts(result)
  end
end
