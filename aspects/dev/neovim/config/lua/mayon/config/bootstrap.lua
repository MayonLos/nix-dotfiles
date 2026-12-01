local M = {}

-- The lz.n graph is registered as specs; the payload roots stay reachable as
-- loaded modules, so count them without requiring anything extra at startup.
local function config_roots()
	local roots = 0
	for name, specs in pairs(package.loaded) do
		if type(name) == "string" and name:match("^mayon%.plugins%.") and type(specs) == "table" then
			roots = roots + #specs
		end
	end
	return roots
end

-- Nix payloads come in two shapes: startup/ payloads are preloaded before
-- VIMINIT, opt/ payloads appear in 'runtimepath' after their first packadd.
local function loaded_payloads(plugins)
	local dependencies = plugins.dependencyMap or {}
	local loaded = #(plugins.startup_plugins or {})
	for _, dir in ipairs(vim.split(vim.o.runtimepath, ",", { plain = true })) do
		local name = dir:match("/pack/[^/]+/opt/([^/]+)$")
		if name and dependencies[name] ~= nil then
			loaded = loaded + 1
		end
	end
	return loaded
end

local function lsp_status()
	local ok, clients = pcall(vim.lsp.get_clients)
	if not ok then
		return "unavailable"
	end
	local names = {}
	for _, client in ipairs(clients) do
		names[#names + 1] = client.name
	end
	if #names == 0 then
		return "0 active"
	end
	return #names .. " active · " .. table.concat(names, ", ")
end

local function ai_provider()
	local ok, provider = pcall(function()
		return require("mayon.features.ai_completion").provider
	end)
	return ok and tostring(provider or "unknown") or "unavailable"
end

local function git_branch()
	local ok, result = pcall(vim.system, { "git", "rev-parse", "--abbrev-ref", "HEAD" }, {
		cwd = vim.fn.getcwd(),
		text = true,
	})
	if not ok then
		return "none"
	end
	local ok_wait, out = pcall(function()
		return result:wait(500)
	end)
	if not ok_wait or out.code ~= 0 then
		return "none"
	end
	local branch = (out.stdout or ""):gsub("%s+$", "")
	return branch ~= "" and branch or "none"
end

local function report_startup()
	local plugins = require("mayon.generated.plugins")
	local total = vim.tbl_count(plugins.dependencyMap or {})
	vim.notify(
		table.concat({
			("startup: %.2f ms"):format(vim.g.mayon_startup_ms or 0),
			("payloads: %d/%d loaded"):format(loaded_payloads(plugins), total),
			("config roots: %d lazy specs"):format(config_roots()),
			"LSP clients: " .. lsp_status(),
			"AI provider: " .. ai_provider(),
			"Git branch: " .. git_branch(),
		}, "\n"),
		vim.log.levels.INFO,
		{ title = "Editor Startup" }
	)
end

local function show_startup()
	local ok, err = pcall(report_startup)
	if not ok then
		vim.notify("startup status unavailable: " .. tostring(err), vim.log.levels.WARN, { title = "Editor Startup" })
	end
end

function M.setup()
	local started = vim.uv.hrtime()
	require("mayon.config.options").setup()
	require("vim._core.ui2").enable()
	require("mayon.ui.theme").setup()
	require("mayon.config.loader").setup()
	-- Rename stays protected even before the explorer is opened. Explorer trash
	-- is wired by its config callback, before any action can run.
	require("snacks").rename.rename_file = function(...)
		return require("mayon.features.fileops").rename_file(...)
	end
	local function sessions()
		local feature = require("mayon.features.sessions")
		feature.setup()
		return feature
	end
	vim.api.nvim_create_autocmd({ "BufReadPre", "BufNewFile", "DirChanged" }, {
		once = true,
		callback = sessions,
	})
	for lhs, method in pairs({ ps = "load", pl = "last", pd = "disable" }) do
		vim.keymap.set("n", "<leader>" .. lhs, function()
			sessions()[method]()
		end, {
			desc = ({ ps = "Load Project Session", pl = "Load Last Session", pd = "Pause Session Saving" })[lhs],
		})
	end
	vim.api.nvim_create_user_command("Urls", function(cmd)
		require("mayon.features.urls").pick_dir(cmd.args)
	end, { nargs = "?", complete = "dir", desc = "Pick URL from Directory" })
	vim.api.nvim_create_user_command("UrlsBuffer", function()
		require("mayon.features.urls").pick_buffer()
	end, { desc = "Pick URL from Buffer" })
	require("mayon.features.scratch").setup()
	require("mayon.features.ime").setup()
	-- Formula handling is only initialized in relevant documents.
	vim.api.nvim_create_autocmd("FileType", {
		pattern = { "markdown", "tex", "latex", "typst", "codecompanion" },
		once = true,
		callback = function()
			require("mayon.features.math_preview").setup()
		end,
	})
	require("mayon.config.keymaps").setup()
	require("mayon.config.autocmds").setup()
	require("mayon.ui.extras").setup()
	-- matchit is already loaded by $VIMRUNTIME/plugin/matchit.vim before user
	-- config runs; no FileType packadd is needed to make it available.
	-- The dashboard's first frame needs only this rail. Load the full editing
	-- statusline after that frame, or synchronously when a document is opened.
	vim.o.statusline = "%#MayonModeNumber# ● %*N · dashboard%=%#StatusLine#q Quit "
	local function statusline()
		require("mayon.ui.statusline").setup()
	end
	vim.api.nvim_create_autocmd("FileType", {
		callback = function(ev)
			if ev.match ~= "snacks_dashboard" then
				statusline()
				return true
			end
		end,
	})
	vim.api.nvim_create_autocmd("UIEnter", {
		once = true,
		callback = function()
			vim.schedule(function()
				-- The tabline needs a tab page and a real UI; installing it with
				-- the first frame keeps it out of the headless startup path.
				require("mayon.ui.tabline").setup()
				statusline()
				local s = sessions()
				s.auto_restore()
			end)
		end,
	})
	vim.g.mayon_config_loaded = true
	vim.g.mayon_startup_ms = (vim.uv.hrtime() - started) / 1e6
	vim.api.nvim_create_user_command(
		"EditorStartup",
		show_startup,
		{ desc = "Show startup time, Nix payloads, LSP, AI and Git status" }
	)
end
return M
