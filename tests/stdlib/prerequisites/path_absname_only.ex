defmodule NativePathAbsnameOnly do
  def main do
    "./leaf" = Path.absname("leaf", ".")
    :ok
  end
end
