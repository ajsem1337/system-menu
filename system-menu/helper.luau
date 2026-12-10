--!nonstrict

-- The bundled system-menu-helper for this CPU, built from src/ in the plugin's
-- repository. It replaces the earlier Python scripts, so no interpreter is needed.
local M = {}

local supported = { x86_64 = true, aarch64 = true }

function M.path()
    local arch = (noctalia.readFile("/proc/sys/kernel/arch") or "x86_64"):match("^%s*(.-)%s*$")
    if not supported[arch] then return nil, arch end
    return noctalia.pluginDir() .. "/bin/" .. arch .. "/system-menu-helper", arch
end

return M
