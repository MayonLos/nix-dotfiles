-- Loading inventory regression line (plan P2): the empty editor and the first
-- document must stay inside the startup budget. Run once per scenario from the
-- core check, each invocation in a fresh wrapper process:
--
--   NVIM_STARTUP_INVENTORY=empty|txt|lua NVIM_TEST_FILE=.../startup_inventory.lua
--
-- The allowlists below are the loading contract, not a snapshot of incidental
-- modules: add a module there only together with its documented owner.
local scenario = vim.env.NVIM_STARTUP_INVENTORY or "empty"

local function loaded_modules()
	local names = {}
	for name in pairs(package.loaded) do
		if type(name) == "string" then
			names[#names + 1] = name
		end
	end
	table.sort(names)
	return names
end

local boot_modules = loaded_modules()
local boot_autocmds = #vim.api.nvim_get_autocmds({})
local boot_plugin_roots = {}
do
	local manifest_names = require("mayon.generated.plugins").manifest
	local roots = {}
	for _, record in ipairs(manifest_names) do
		roots[record.lua] = true
	end
	for _, dir in ipairs(vim.split(vim.o.runtimepath, ",", { plain = true })) do
		local name = dir:match("/pack/[^/]+/opt/([^/]+)$")
		if name and roots[name] then
			boot_plugin_roots[#boot_plugin_roots + 1] = name
		end
	end
	table.sort(boot_plugin_roots)
end

assert(
	#boot_plugin_roots == 0,
	"empty startup must not packadd a plugin root: " .. table.concat(boot_plugin_roots, ", ")
)
assert(
	not package.loaded["mayon.ui.tabline"]
		and not package.loaded["mayon.ui.statusline"]
		and not package.loaded["heirline"],
	"empty startup must defer the document header and full statusline"
)
assert(#boot_modules <= 88, "empty startup loaded " .. #boot_modules .. " modules (budget 88)")
assert(boot_autocmds <= 450, "empty startup registered " .. boot_autocmds .. " autocommands (budget 450)")

-- Allowed-module contract: every module that exists before UIEnter/FileType.
local allowed_mayon = {
	"mayon.config.autocmds",
	"mayon.config.bootstrap",
	"mayon.config.keymaps",
	"mayon.config.loader",
	"mayon.config.options",
	"mayon.features.ime",
	"mayon.features.scratch",
	-- The packaged editor loads the build-time highlight cache; a development
	-- config falls back to the live onedark adapter and never has this module.
	"mayon.generated_highlights",
	"mayon.generated.plugins",
	"mayon.generated.runtime",
	"mayon.generated.theme",
	"mayon.kinds",
	"mayon.plugins.ai",
	"mayon.plugins.completion",
	"mayon.plugins.decorations",
	"mayon.plugins.editing",
	"mayon.plugins.formatting",
	"mayon.plugins.git",
	"mayon.plugins.languages",
	"mayon.plugins.layout",
	"mayon.plugins.lint",
	"mayon.plugins.lua",
	"mayon.plugins.markdown",
	"mayon.plugins.navigation",
	"mayon.plugins.snacks",
	"mayon.plugins.treesitter",
	"mayon.plugins.utility",
	"mayon.ui.extras",
	"mayon.ui.notifications",
	"mayon.ui.terminal",
	"mayon.ui.theme",
	-- P4 split the theme adapter into one module per visual domain; all of them
	-- load with the single theme require during setup.
	"mayon.ui.theme.ai",
	"mayon.ui.theme.compat",
	"mayon.ui.theme.core",
	"mayon.ui.theme.diagnostics",
	"mayon.ui.theme.floats",
	"mayon.ui.theme.markdown",
	"mayon.ui.theme.pickers",
	"mayon.ui.theme.statusline",
	"mayon.ui.theme.terminal",
	"mayon.util",
}
local allowed_other = {
	bit = true,
	coroutine = true,
	debug = true,
	io = true,
	jit = true,
	["jit.opt"] = true,
	lpeg = true,
	luv = true,
	["lz.n"] = true,
	["lz.n.handler"] = true,
	["lz.n.handler.cmd"] = true,
	["lz.n.handler.colorscheme"] = true,
	["lz.n.handler.event"] = true,
	["lz.n.handler.ft"] = true,
	["lz.n.handler.keys"] = true,
	["lz.n.handler.lazy"] = true,
	["lz.n.handler.state"] = true,
	["lz.n.loader"] = true,
	["lz.n.spec"] = true,
	-- Nvim 0.13 runtime rewrites loaded by default (autoread watcher,
	-- matchparen); they are runtime modules, not plugin leaks.
	["nvim.autoread"] = true,
	["nvim.matchparen"] = true,
	math = true,
	mpack = true,
	onedark = true,
	["onedark.colors"] = true,
	["onedark.highlights"] = true,
	["onedark.palette"] = true,
	["onedark.terminal"] = true,
	["onedark.util"] = true,
	os = true,
	package = true,
	snacks = true,
	["snacks.explorer"] = true,
	["snacks.rename"] = true,
	string = true,
	["string.buffer"] = true,
	table = true,
}
local allowed_mayon_set = {}
for _, name in ipairs(allowed_mayon) do
	allowed_mayon_set[name] = true
end
local unexpected = {}
for _, name in ipairs(boot_modules) do
	if name:match("^mayon%.") then
		if not allowed_mayon_set[name] then
			unexpected[#unexpected + 1] = name
		end
	elseif not name:match("^vim%.") and not name:match("^_") and not allowed_other[name] then
		unexpected[#unexpected + 1] = name
	end
end
assert(
	#unexpected == 0,
	"empty startup loaded modules outside the loading contract: " .. table.concat(unexpected, ", ")
)
assert(#boot_modules >= 60, "empty startup lost most of its module inventory: " .. #boot_modules)

-- The startup layer stays exactly three payloads.
local plugins_data = require("mayon.generated.plugins")
local startup = {}
for _, name in ipairs(plugins_data.startup_plugins or {}) do
	startup[#startup + 1] = name
end
table.sort(startup)
assert(
	table.concat(startup, ",") == "lz.n,onedark.nvim,snacks.nvim",
	"startup payloads changed: " .. table.concat(startup, ", ")
)

-- :EditorStartup must expose the six documented fields.
do
	local captured
	local original = vim.notify
	vim.notify = function(message, level, opts)
		captured = { message = tostring(message), level = level, title = opts and opts.title }
	end
	vim.cmd("EditorStartup")
	vim.notify = original
	assert(captured and captured.title == "Editor Startup", "EditorStartup did not notify: " .. vim.inspect(captured))
	for _, field in ipairs({
		"startup:",
		"payloads:",
		"config roots:",
		"LSP clients:",
		"AI provider:",
		"Git branch:",
	}) do
		assert(captured.message:find(field, 1, true), "EditorStartup field missing: " .. field)
	end
	local loaded, total = captured.message:match("payloads: (%d+)/(%d+) loaded")
	assert(tonumber(loaded) == 3, "EditorStartup must report the three startup payloads: " .. captured.message)
	assert(
		tonumber(total) == vim.tbl_count(plugins_data.dependencyMap),
		"EditorStartup payload total must match the dependency map: " .. captured.message
	)
end

if scenario == "empty" then
	print(("startup inventory: empty %d modules, %d autocommands, 0 plugin roots"):format(#boot_modules, boot_autocmds))
	return
end

-- First document: a .txt keeps the editing plugin surface lazy, a .lua adds the
-- project-local Lua tooling (lazydev). Both must stay at or below ten roots.
local fixture = vim.fn.tempname() .. (scenario == "lua" and ".lua" or ".txt")
vim.fn.writefile({ scenario == "lua" and "local value = 1" or "plain text" }, fixture)
vim.cmd.edit(vim.fn.fnameescape(fixture))
-- Opening a document is synchronous; client attach and plugin setup run in the
-- event loop afterwards. Record the state the open path itself produced.
local completion_loaded_on_open = package.loaded["mayon.features.completion"] ~= nil
vim.wait(1000)

local manifest = {}
for _, record in ipairs(plugins_data.manifest) do
	manifest[record.lua] = true
end
local roots = {}
for _, dir in ipairs(vim.split(vim.o.runtimepath, ",", { plain = true })) do
	local name = dir:match("/pack/[^/]+/opt/([^/]+)$")
	if name and manifest[name] then
		roots[#roots + 1] = name
	end
end
table.sort(roots)

for _, lazy in ipairs({
	"aerial.nvim",
	"gitsigns.nvim",
	"mini.ai",
	"nvim-treesitter-context",
	"nvim-treesitter-textobjects",
}) do
	assert(
		not vim.tbl_contains(roots, lazy),
		"first document must not load " .. lazy .. ": " .. table.concat(roots, ", ")
	)
end
assert(
	not package.loaded["conform"] and not package.loaded["lint"],
	"first document must not load conform or nvim-lint before the first save"
)
-- Native completion installs on InsertEnter; opening a document does not need
-- the insert-mode contract yet. (A language server attached during the wait may
-- load the module through LspAttach, so assert on the open path itself, then
-- verify the lazy entry still installs the contract.)
assert(not completion_loaded_on_open, "first document must not load native completion before InsertEnter")
vim.api.nvim_exec_autocmds("InsertEnter", {})
assert(package.loaded["mayon.features.completion"], "InsertEnter must load native completion")
assert(
	vim.fn.maparg("<Tab>", "i") ~= "" and vim.fn.maparg("<C-Space>", "i") ~= "",
	"InsertEnter must install the native completion insert contract"
)
if scenario == "txt" then
	assert(#roots <= 8, "first .txt loaded " .. #roots .. " plugin roots (budget 8): " .. table.concat(roots, ", "))
	assert(not package.loaded["lazydev"], "first .txt must not load the Lua tooling")
	-- No language server is configured for "text": the LSP graph must stay out
	-- of the first plain document (it still gets the fold surface). A plugin's
	-- color refresh may still require the vim.lsp module table; what matters is
	-- that no server config is registered or enabled.
	assert(not package.loaded["mayon.lsp"], "first .txt must not initialize the LSP graph")
	assert(not package.loaded["mayon.lsp.servers"], "first .txt must not configure language servers")
	assert(not vim.lsp.is_enabled("lua_ls"), "first .txt must not enable a language server")
else
	assert(#roots <= 10, "first .lua loaded " .. #roots .. " plugin roots (budget 10): " .. table.concat(roots, ", "))
	assert(package.loaded["lazydev"], "first .lua must load lazydev: " .. fixture)
	-- The first Lua document has a configured server, so the LSP graph starts.
	assert(package.loaded["vim.lsp"], "first .lua must start the LSP graph")
	assert(package.loaded["mayon.lsp.servers"], "first .lua must configure language servers")
end

vim.fn.delete(fixture)
print(("startup inventory: first .%s %d plugin roots (%s)"):format(scenario, #roots, table.concat(roots, ", ")))
