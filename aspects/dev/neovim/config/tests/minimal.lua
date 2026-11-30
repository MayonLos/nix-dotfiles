-- Minimal package profile contract: the debug tool closure is gone, while the
-- editor (LSP, completion, formatting, plugins) still loads and debug entry
-- points explain the missing tools instead of raising.
local runtime = require("mayon.generated.runtime")
local tools = runtime.tools or {}
for _, name in ipairs({ "gdb", "codelldb", "probe_rs", "debugpy_python", "java_debug_manifest", "jdtls" }) do
	assert(tools[name] == nil, "minimal profile must not inject debug tool: " .. name)
end
assert(tools.copilot and tools.sqlite3, "minimal profile keeps the non-debug tools")
assert(runtime.versions.codecompanion, "minimal profile keeps non-debug versions")

local notifications = {}
local notify = vim.notify
vim.notify = function(message, level, opts)
	notifications[#notifications + 1] = {
		message = tostring(message),
		level = level,
		title = opts and opts.title,
	}
end
local debug = require("mayon.features.debug")
assert(debug.available() == false, "debug feature must report the missing tools")
local stats = { select = debug.select(), breakpoint = debug.breakpoint("condition") }
assert(stats.select == nil and stats.breakpoint == nil, "debug entry points must be no-ops without tools")
local ok, err = pcall(debug.listen)
assert(ok, "debug listen must not raise without tools: " .. tostring(err))
debug.setup() -- must stay idempotent and silent when unavailable
vim.notify = notify
assert(#notifications >= 1, "debug entry points must notify the missing profile")
assert(
	notifications[1].message:find("profile", 1, true) and notifications[1].level == vim.log.levels.WARN,
	"debug notice should mention the package profile as a WARN: " .. vim.inspect(notifications[1])
)

-- LSP setup still succeeds; jdtls uses the generated PATH command instead of
-- the packaged debugger command.
require("mayon.lsp").setup()
local generated = require("mayon.generated.languages").servers
local expected = vim.tbl_count(generated) + (vim.lsp.is_enabled("copilot") and 1 or 0)
assert(#vim.lsp.get_configs({ enabled = true }) == expected, "minimal LSP config inventory changed")
assert(
	type(vim.lsp.config.jdtls.cmd) == "table" and vim.lsp.config.jdtls.cmd[1] == "jdtls",
	"minimal jdtls must fall back to the generated PATH command"
)
assert(vim.tbl_count(require("mayon.generated.languages").formatters) > 0, "formatting data must stay available")
assert(require("snacks").config.picker ~= nil, "plugin payloads must stay loaded")
print("Minimal profile checks passed")
