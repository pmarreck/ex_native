defmodule PortableGreeting do
  defmacro message do
    text = :unicode.characters_to_nfc_binary("cafe\u0301🍊")
    digest = Base.encode16(:crypto.hash(:sha256, text), case: :lower)

    quote do
      unquote(text <> "|" <> digest)
    end
  end
end

defmodule NativePortableGreeting do
  require PortableGreeting
  def main, do: IO.puts(PortableGreeting.message())
end
