defmodule NativePathExpandOnly do
  def main do
    "/leaf" = Path.expand("/base/../leaf")
    :ok
  end
end
