defmodule MixedTypes do
  @type zz :: integer()
  @opaque a(t) :: {t, zz()}
  @typep c :: zz()
  @callback test() :: zz()
  @optional_callbacks test: 0
  @type bb(x) :: a(x)
  @opaque y :: integer()
  @typep dd :: zz()
  @spec foo(c()) :: dd()
  def foo(n), do: n
end
