defmodule NativeOsEnvironmentContract do
  def main do
    IO.inspect(Enum.sort(:os.env()), charlists: :as_lists)
    IO.inspect(Enum.sort(:os.getenv()), charlists: :as_lists)
    IO.inspect(Enum.sort(Map.to_list(System.get_env())))
    IO.inspect(:os.getenv(String.to_charlist("EXN_MISSING"), {:arbitrary, :term}))
    IO.inspect(:os.getenv(String.to_charlist("EXN_EMPTY"), {:arbitrary, :term}))
    IO.inspect(:os.getenv(String.to_charlist("EXN_INVALID"), :fallback))
    print_invalid_name(String.to_charlist("EXN_=INVALID"))
    print_invalid_name(String.to_charlist("EXN_\0INVALID"))
  end

  defp print_invalid_name(name) do
    IO.inspect(:os.getenv(name, fallback()))
  rescue
    error in ArgumentError -> IO.puts(Exception.message(error))
  end

  defp fallback do
    IO.puts("evaluated environment default")
    :fallback
  end
end
