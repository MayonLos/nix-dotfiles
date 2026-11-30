-- Headless runtime inventory used by the refactor baseline and the manifest
-- checks: loaded modules, autocommands, mappings, user commands, LSP clients and
-- the Nix-generated plugin payload graph. Run through the wrapper so VIMINIT has
-- loaded the real configuration:
--
--   NVIM_EXPORT_OUT=/tmp/state.json nvim --headless \
--     -c 'luafile <config>/tests/export_state.lua' -c 'qa!'
--
-- The report is JSON. Lists that have no meaningful order are sorted so two
-- exports can be diffed; nothing here mutates editor state.
local plugins_data = require("mayon.generated.plugins")
local runtime_data = require("mayon.generated.runtime")

local settle_ms = tonumber(vim.env.NVIM_EXPORT_SETTLE_MS or "") or 1000
vim.wait(settle_ms)

local function sorted_keys(map)
	local keys = {}
	for key in pairs(map) do
		if type(key) == "string" then
			keys[#keys + 1] = key
		end
	end
	table.sort(keys)
	return keys
end

local function sorted_values(values)
	local copy = {}
	for _, value in ipairs(values) do
		copy[#copy + 1] = value
	end
	table.sort(copy)
	return copy
end

local function utf8_safe(value)
	if type(value) == "string" then
		return value
	end
	return tostring(value)
end

-- package.loaded: sorted module names, never the loader values themselves.
local modules = sorted_keys(package.loaded)

-- Autocommands: the observer only needs the dispatch inventory, not callbacks.
local autocmds = {}
local autocmd_count = 0
for _, autocmd in ipairs(vim.api.nvim_get_autocmds({})) do
	autocmd_count = autocmd_count + 1
	autocmds[#autocmds + 1] = {
		event = autocmd.event,
		group = autocmd.group_name or "",
		pattern = autocmd.pattern or "",
		once = autocmd.once or false,
		nested = autocmd.nested or false,
		desc = autocmd.desc or "",
	}
end
table.sort(autocmds, function(left, right)
	return table.concat({ left.event, left.group, left.pattern })
		< table.concat({ right.event, right.group, right.pattern })
end)

-- Mappings: one entry per mode; callbacks are reported as booleans.
local mappings = {}
for _, mode in ipairs({ "n", "v", "x", "s", "o", "i", "l", "c", "t" }) do
	local ok, keymaps = pcall(vim.api.nvim_get_keymap, mode)
	if not ok then
		goto continue_modes
	end
	for _, keymap in ipairs(keymaps) do
		mappings[#mappings + 1] = {
			mode = mode,
			lhs = keymap.lhs,
			desc = keymap.desc or "",
			noremap = keymap.noremap or false,
			silent = keymap.silent or false,
			expr = keymap.expr or false,
			callback = type(keymap.callback) == "function",
			rhs = keymap.rhs and utf8_safe(keymap.rhs) or "",
		}
	end
	::continue_modes::
end
table.sort(mappings, function(left, right)
	return table.concat({ left.mode, left.lhs }) < table.concat({ right.mode, right.lhs })
end)

-- User commands: names, argument shape and description; no command bodies.
local commands = {}
for _, name in ipairs(sorted_keys(vim.api.nvim_get_commands({}))) do
	local command = vim.api.nvim_get_commands({})[name]
	commands[#commands + 1] = {
		name = name,
		nargs = command.nargs or "",
		bang = command.bang or false,
		bar = command.bar or false,
		register = command.register or false,
		desc = command.desc or "",
	}
end

-- LSP clients: attach inventory for the current process.
local lsp_clients = {}
for _, client in ipairs(vim.lsp.get_clients({})) do
	lsp_clients[#lsp_clients + 1] = {
		id = client.id,
		name = client.name,
		bufnr = client.bufnr,
		root_dir = client.root_dir or "",
		initialized = client.initialized or false,
	}
end
table.sort(lsp_clients, function(left, right)
	return left.id < right.id
end)

-- Plugin payload inventory: directories the wrapped packpath exposes. The
-- wrapper prepends its own pack directory, so inspect only that first entry:
-- the rest of the packpath comes from the caller's profile and is not part of
-- the Nix payload set. This is the payload inventory, independent of which
-- optional plugin got packadd'ed.
local packpath = vim.split(vim.o.packpath, ",", { plain = true })
local startup_payloads, optional_payloads = {}, {}
for _, packdir in ipairs({ packpath[1] }) do
	for _, kind in ipairs({ "start", "opt" }) do
		for _, path in ipairs(vim.fn.glob(packdir .. "/pack/*/" .. kind .. "/*", false, true)) do
			local name = vim.fs.basename(path)
			if kind == "start" then
				startup_payloads[#startup_payloads + 1] = name
			else
				optional_payloads[#optional_payloads + 1] = name
			end
		end
	end
end

local version = vim.version()
local report = {
	nvim = {
		version = ("%d.%d.%d"):format(version.major, version.minor, version.patch),
		headless = #vim.api.nvim_list_uis() == 0,
	},
	startup = {
		mayon_startup_ms = vim.g.mayon_startup_ms,
		config_loaded = vim.g.mayon_config_loaded or false,
		colors_name = vim.g.colors_name or "",
		startup_plugins = sorted_values(plugins_data.startup_plugins or {}),
	},
	generated = {
		versions = runtime_data.versions or {},
		tools = sorted_keys(runtime_data.tools or {}),
		parser_runtime = runtime_data.parser_runtime or {},
		nix_options = runtime_data.nix_options ~= nil,
	},
	plugins = {
		dependency_map = plugins_data.dependencyMap or {},
		wrapper_packdir = packpath[1] or "",
		dependency_count = #sorted_keys(plugins_data.dependencyMap or {}),
		start_payloads = sorted_values(startup_payloads),
		optional_payloads = sorted_values(optional_payloads),
		start_payload_count = #startup_payloads,
		optional_payload_count = #optional_payloads,
	},
	runtime = {
		autocmd_count = autocmd_count,
		autocmds = autocmds,
		commands = commands,
		command_count = #commands,
		lsp_clients = lsp_clients,
		lsp_client_count = #lsp_clients,
		mappings = mappings,
		mapping_count = #mappings,
		modules = modules,
		module_count = #modules,
	},
}

local encoded = vim.json.encode(report)
local output = vim.env.NVIM_EXPORT_OUT
if not output or output == "" then
	output = vim.fs.joinpath(vim.fn.stdpath("state"), "mayon-state-export.json")
end
local file = assert(io.open(output, "wb"))
assert(file:write(encoded .. "\n"))
assert(file:close())
print(
	("state export: %d modules, %d autocmds, %d mappings, %d commands, %d LSP clients, %d payloads -> %s"):format(
		#modules,
		autocmd_count,
		#mappings,
		#commands,
		#lsp_clients,
		#startup_payloads + #optional_payloads,
		output
	)
)
