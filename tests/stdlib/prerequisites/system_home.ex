defmodule NativeSystemHomeContract do
  def main do
    IO.inspect(:init.get_argument(:home), charlists: :as_lists)
    IO.inspect(System.user_home())
    IO.inspect(required())
  rescue
    error in RuntimeError -> IO.puts(Exception.message(error))
  end

  def required, do: System.user_home!()
end
