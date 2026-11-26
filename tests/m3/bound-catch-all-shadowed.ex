defmodule NativeShadowedCatchAll do
  def main do
    result =
      try do
        IO.puts("body")
        "normal"
      rescue
        _ -> "rescued"
        issue -> Exception.message(issue)
      end

    IO.puts(result)
  end
end
