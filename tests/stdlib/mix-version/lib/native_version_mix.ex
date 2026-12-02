defmodule NativeVersionMix do
  def main do
    version = Version.parse!("1.2.3-pre+build")
    requirement = Version.parse_requirement!(">= 1.0.0")
    IO.puts(String.Chars.to_string(version))
    IO.puts(inspect(requirement))
    missing()
    :ok
  end

  defp missing do
    Version.parse!("bad")
  rescue
    error in Version.InvalidVersionError -> IO.puts(Exception.message(error))
  end
end
