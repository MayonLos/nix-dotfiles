local lua_workspace = require("mayon.features.lua_workspace")

local function root_dir(bufnr, on_dir)
	local filename = vim.api.nvim_buf_get_name(bufnr)
	local directory = vim.fs.dirname(filename)
	local project_config = vim.fs.find(
		{ ".luarc.json", ".luarc.jsonc" },
		{ path = directory, upward = true, type = "file", follow = true, limit = 1 }
	)[1]
	if project_config then
		on_dir(vim.fs.dirname(project_config))
		return
	end
	local config_root = lua_workspace.root_for_path(filename)
	if config_root then
		on_dir(config_root)
		return
	end
	local root_markers = require("mayon.generated.languages").servers.lua_ls.root_markers
	local root = vim.fs.root(directory, root_markers) or directory
	on_dir(root)
end

local function before_init(_, config)
	if not config.root_dir or not lua_workspace.is_config_root(config.root_dir) then
		return
	end
	if
		vim.fs.find(
			{ ".luarc.json", ".luarc.jsonc" },
			{ path = config.root_dir, upward = true, type = "file", follow = true, limit = 1 }
		)[1]
	then
		return
	end
	-- Settings sent by the editor win over a project's .luarc.json. Keep the
	-- editor-specific globals/runtime scoped to this checkout only.
	config.settings = config.settings or {}
	config.settings.Lua = config.settings.Lua or {}
	local lua = config.settings.Lua
	lua.runtime = vim.tbl_deep_extend("force", lua.runtime or {}, { version = "LuaJIT" })
	lua.diagnostics = vim.tbl_deep_extend("force", lua.diagnostics or {}, { globals = { "vim", "Snacks" } })
	lua.workspace = vim.tbl_deep_extend("force", lua.workspace or {}, { checkThirdParty = false })
end

local M = {
	config = {
		root_dir = root_dir,
		before_init = before_init,
	},
}

M.before_init = before_init

return M
