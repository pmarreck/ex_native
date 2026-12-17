# Logger belongs to its own OTP application. Exercise omitted fields
# and an explicit override through the same expansion as user structs.
defmodule ExpanderCase.LoggerFormatter do
  def blank, do: %Logger.Formatter{}
  def clock(value), do: %Logger.Formatter{utc_log?: value, metadata: [:pid]}
  def template(%Logger.Formatter{template: template}), do: template
end
