defmodule StdlibCalls.String.Chars.Version do
  def calls do
    for number <- 1..25, pre <- ["", "-rc.2"], build <- ["", "+seed.0"],
      do: {:to_string, [Version.parse!("#{number}.2.3" <> pre <> build)]}
  end
end
