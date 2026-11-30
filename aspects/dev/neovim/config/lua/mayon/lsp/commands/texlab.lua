-- texlab user commands and localleader bindings. Split from the server config
-- so the public command surface has one owner and tests can load it directly.
local M = {}

local commands = {
	TexlabBuild = { method = "textDocument/build", args = {} },
	TexlabForwardSearch = { method = "textDocument/forwardSearch", args = {} },
	TexlabClean = { command = "texlab.cleanAuxiliary" },
}

local function request(name, params)
	local client = vim.lsp.get_clients({ bufnr = 0, name = "texlab" })[1]
	if not client then
		vim.notify(
			"texlab 尚未连接；请确认已安装 LaTeX support 并打开 .tex 文件。",
			vim.log.levels.WARN
		)
		return
	end
	local action = commands[name]
	if action.method then
		client:request(
			action.method,
			params or { textDocument = vim.lsp.util.make_text_document_params(0) },
			function(err)
				if err then
					vim.notify("texlab: " .. err.message, vim.log.levels.ERROR)
				end
			end,
			0
		)
	else
		client:exec_cmd({ command = action.command, arguments = {} }, { bufnr = 0 }, function(err)
			if err then
				vim.notify("texlab: " .. err.message, vim.log.levels.ERROR)
			end
		end)
	end
end

function M.setup()
	vim.api.nvim_create_user_command("TexlabBuild", function()
		request("TexlabBuild")
	end, { desc = "Build LaTeX Project" })
	vim.api.nvim_create_user_command("TexlabForwardSearch", function()
		local params = vim.lsp.util.make_position_params(0, "utf-16")
		request("TexlabForwardSearch", params)
	end, { desc = "Search Forward with SyncTeX" })
	vim.api.nvim_create_user_command("TexlabClean", function()
		request("TexlabClean")
	end, { desc = "Clean LaTeX Files" })
	vim.api.nvim_create_user_command("TexlabToggleBuildOnSave", function()
		local config = vim.lsp.config.texlab
		local build = vim.tbl_get(config, "settings", "texlab", "build")
		build.onSave = not build.onSave
		vim.notify("LaTeX 保存时编译 " .. (build.onSave and "已开启" or "已关闭"), vim.log.levels.INFO)
		for _, client in ipairs(vim.lsp.get_clients({ name = "texlab" })) do
			client:notify("workspace/didChangeConfiguration", { settings = config.settings })
		end
	end, { desc = "Toggle Build on Save" })
	vim.keymap.set("n", ",ll", "<cmd>TexlabBuild<cr>", { desc = "Build LaTeX Project", silent = true })
	vim.keymap.set("n", ",lv", "<cmd>TexlabForwardSearch<cr>", { desc = "Search Forward with SyncTeX", silent = true })
	vim.keymap.set("n", ",lc", "<cmd>TexlabClean<cr>", { desc = "Clean LaTeX Files", silent = true })
end

return M
