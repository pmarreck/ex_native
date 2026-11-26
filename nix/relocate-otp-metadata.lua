-- Update complete C strings only. Preserve byte offsets in installed ELFs.
local file, runpath, interpreter, ncurses = unpack(arg)
local input = assert(io.open(file, "rb"))
local bytes = assert(input:read("*a"))
assert(input:close())

local function literal_pattern(text)
  return (text:gsub("%W", "%%%0"))
end

local function rewrite(old, replacement)
  if old == "" then return end
  local padding = #old - #replacement
  assert(padding >= 0, "ELF metadata replacement is too long")
  bytes = bytes:gsub(literal_pattern(old) .. "%z", function()
    return replacement .. string.rep("\0", padding + 1)
  end)
end

-- patchelf may leave unreferenced strings in the ELF string table.
rewrite(runpath, "")
rewrite(interpreter, "")
rewrite(ncurses .. "/share/terminfo", "/usr/share/terminfo")

-- OTP's C++ assertions retain the build-time locations of compiler headers.
bytes = bytes:gsub("(/nix/store/[%w]+%-[%w._%-]-gcc%-%d[%w._%-]*/include/c%+%+/(.-))%z",
  function(original, header)
    local replacement = "include/c++/" .. header
    return replacement .. string.rep("\0", #original - #replacement + 1)
  end)

local output = assert(io.open(file, "wb"))
assert(output:write(bytes))
assert(output:close())
