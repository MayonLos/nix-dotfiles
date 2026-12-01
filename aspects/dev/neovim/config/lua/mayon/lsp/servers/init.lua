-- LSP server registry: generated language data merged with the per-server
-- adapter tables in this directory. Keeping one file per server means an
-- adapter change cannot regress another language, and the generated contract
-- stays the single source for cmd/filetypes/root_markers.
local M = {}

local generated = require("mayon.generated.languages")
local servers = vim.deepcopy(generated.servers)
local optional_servers = generated.optional_servers
local finalizers = {}

-- Servers with editor-side behaviour beyond the language contribution. The
-- value is the module path; each module returns { config = <merge into the
-- generated server>, finalize = function(server) ... }.
local adapterModules = {
	basedpyright = "mayon.lsp.servers.basedpyright",
	clangd = "mayon.lsp.servers.clangd",
	jdtls = "mayon.lsp.adapters.jdtls",
	lua_ls = "mayon.lsp.servers.lua_ls",
	marksman = "mayon.lsp.servers.marksman",
	matlab_ls = "mayon.lsp.servers.matlab_ls",
	nixd = "mayon.lsp.servers.nixd",
	ruff = "mayon.lsp.servers.ruff",
	texlab = "mayon.lsp.servers.texlab",
	yamlls = "mayon.lsp.servers.yamlls",
}

for name, moduleName in pairs(adapterModules) do
	if servers[name] then
		local adapter = require(moduleName)
		servers[name] = vim.tbl_deep_extend("force", servers[name], adapter.config or {})
		finalizers[name] = adapter.finalize
	end
end

-- Finalize after every merge so adapters can transform the generated cmd lists
-- (nixd worker seeding, jdtls data directory) without relying on load order.
for name, finalize in pairs(finalizers) do
	if finalize then
		finalize(servers[name])
	end
end

function M.available_optional(executable)
	local available = {}
	for name, config in pairs(optional_servers) do
		if executable(config.cmd[1]) == 1 then
			available[name] = config
		end
	end
	return available
end

function M.setup()
	-- Also registered before the first buffer by mayon.config.options; keeping
	-- it here makes the mapping active for callers that initialize the LSP
	-- graph directly (tests, ad-hoc :lua) without the startup filetype hooks.
	vim.filetype.add({ extension = { mdx = "markdown" } })
	for name, config in pairs(servers) do
		vim.lsp.config(name, config)
	end
	local enabled = vim.tbl_keys(servers)
	for name, config in pairs(M.available_optional(vim.fn.executable)) do
		vim.lsp.config(name, config)
		enabled[#enabled + 1] = name
	end
	vim.lsp.enable(enabled)
	require("mayon.lsp.commands.texlab").setup()
end

M.servers = servers

-- Test seams: adapter internals are exercised directly by tests/lsp.lua.
M._lua_ls_before_init = require("mayon.lsp.servers.lua_ls").before_init
M._nixd_options_for_repository = require("mayon.lsp.servers.nixd").options_for_repository

return M
