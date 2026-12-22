defmodule Owner.Source do
  def who, do: :source
end

defmodule Owner.Target do
  def who, do: :target
end

defmodule Owner.Helper do
  alias Owner.Source, as: Choice

  defmacro targets do
    quote do
      {Choice.who(), alias!(Choice).who(), Choice, alias!(Choice), alias!(:ok)}
    end
  end
end

defmodule Owner.Client do
  require Owner.Helper
  alias Owner.Target, as: Choice

  def run do
    IO.inspect(Owner.Helper.targets())
    IO.inspect({Choice.who(), alias!(__MODULE__.Nested)})
  end
end
