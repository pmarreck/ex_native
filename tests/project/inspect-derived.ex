defmodule InspectDerived.Only do
  @derive {Inspect, only: [:c, :a]}
  defstruct [:b, :c, secret: "hidden-marker", a: 1]
end

defmodule InspectDerived.Account do
  # As a schema library derives it from the fields declared as redacted.
  @redacted [:password, :"reset token"]
  @derive [{Inspect, except: @redacted}]
  defstruct email: "a@example.org", password: "hidden-marker", "reset token": nil, ok?: true
end

defmodule InspectDerived.All do
  @derive {Inspect, only: [:b, :a]}
  defstruct [:a, :b]
end

defmodule InspectDerived.None do
  @derive {Inspect, only: []}
  defstruct secret: "hidden-marker"
end

defmodule InspectDerived.Plain do
  @derive Inspect
  defstruct a: 1
end

defmodule InspectDerived.Optional do
  @derive {Inspect, optional: [:n, :f, :t, :b, :s, :l, :e, :m, :p]}
  defstruct n: 1, f: 2.0, t: nil, b: false, s: "s", l: [1, "x"], e: [], m: %{}, p: {:ok, 0}, z: 0
end

defmodule InspectDerived.Both do
  # An optional field that is left out stays so with another value.
  @derive {Inspect, except: [:secret], optional: [:secret, :a]}
  defstruct [:secret, :b, a: 1]
end

defmodule InspectDerived.Every do
  @derive {Inspect, optional: :all}
  defstruct a: 1, b: nil
end

defmodule InspectDerived.Failure do
  @derive {Inspect, only: [:message]}
  defexception message: "failed", secret: "hidden-marker"
end

defmodule InspectDerived do
  alias InspectDerived.Account
  alias InspectDerived.All
  alias InspectDerived.Both
  alias InspectDerived.Every
  alias InspectDerived.Failure
  alias InspectDerived.None
  alias InspectDerived.Only
  alias InspectDerived.Optional
  alias InspectDerived.Plain

  # The same text in every way that shows the value.
  defmacrop show(value) do
    quote do
      value = unquote(value)
      IO.puts(inspect(value))
      IO.inspect(value)

      try do
        :none = value
        IO.puts("matched")
      rescue
        e in MatchError -> IO.puts(Exception.message(e))
      end
    end
  end

  def run do
    show(%Only{})
    show(%Only{c: "text", secret: "other hidden-marker"})
    show(%Account{})
    show(%Account{email: "b@example.org", "reset token": "hidden-marker"})
    show(%All{a: 1})
    show(%None{})
    show(%Plain{})
    show(%Failure{})
    show(%Failure{message: "other"})

    show(%Optional{})
    show(%Optional{n: 2, f: 2.5, t: true, s: "t"})
    show(%Optional{l: [1, "y"], e: [0], m: %{a: 1}, p: {:ok, 1}})
    show(%Optional{b: true, l: [1], p: {:error, 0}, z: 1})
    # An optional field is compared as `==` does.
    show(%Optional{n: 1.0, f: 2, l: [1.0, "x"], p: {:ok, -0.0}})
    show(%Both{})
    show(%Both{secret: "hidden-marker", a: 2})
    show(%Every{})
    show(%Every{b: 1})

    # Inside of other values, and with options.
    show([%None{}, %None{}])
    show(%{account: %Account{}})
    show({:ok, [%Optional{}, %Optional{z: 5}]})
    IO.puts(inspect(%Only{c: Enum.to_list(1..40)}, pretty: true, width: 60))
    for limit <- [1, 2, 3], do: IO.puts(limited(limit))
    IO.inspect(%Account{}, label: "account")
    IO.puts("interpolated: #{inspect(%Account{ok?: false})}")
    # The library derives this one, with an optional field.
    show(%URI{scheme: "https", host: "example.org", path: "/a"})
    show([%URI{authority: "example.org"}])
    changed(%Account{})
  end

  defp limited(1), do: inspect(%Only{}, limit: 1)
  defp limited(2), do: inspect(%Only{}, limit: 2)
  defp limited(3), do: inspect(%Only{}, limit: 3)

  defp changed(account) do
    show(%{account | password: "new hidden-marker"})
    show(%{account | ok?: nil})
    :ok
  end

  # The report of an uncaught error.
  def crash do
    value = {:account, %Account{}, %Both{b: "visible"}}
    :none = value
    :ok
  end
end
