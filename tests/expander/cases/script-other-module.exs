# A script whose one statement calls a module it does not declare, which
# the frontend wraps in a module named by the SHA-256 of the script's path.
defmodule ExpanderScriptOtherModule do
  def run, do: :ok
end

System.version()
