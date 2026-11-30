local embedded = require("mayon.features.embedded")

local M = {
	config = {
		before_init = function(params)
			-- Neovim 0.12 negotiates LSP 3.17 positionEncodings. The pinned
			-- lspconfig also sends the deprecated clangd offsetEncoding extension.
			params.capabilities.offsetEncoding = nil
		end,
	},
}

function M.finalize(config)
	-- clangd searches every parent of the file and its build/, so a subproject
	-- below the Git root can own the database.
	local group = vim.api.nvim_create_augroup("MayonLanguageWorkspaceHints", { clear = true })
	local warned = {}
	vim.api.nvim_create_autocmd("LspAttach", {
		group = group,
		callback = function(event)
			local client = vim.lsp.get_client_by_id(event.data and event.data.client_id)
			if not client or client.name ~= "clangd" then
				return
			end
			local root = client.config.root_dir
			if not root or warned[root] then
				return
			end
			local found = false
			for dir in vim.fs.parents(vim.api.nvim_buf_get_name(event.buf)) do
				found = vim.fn.filereadable(dir .. "/compile_commands.json") == 1
					or vim.fn.filereadable(dir .. "/build/compile_commands.json") == 1
				if found or dir == root then
					break
				end
			end
			if not found then
				warned[root] = true
				vim.notify(
					"未找到 compile_commands.json，多文件项目的头文件可能报错。CMake/Meson 配置到 build/ 即自动生成；Makefile 用 bear -- make。生成后 :LspRestart。",
					vim.log.levels.INFO,
					{ title = "clangd" }
				)
			end
		end,
	})
	embedded.configure_clangd(config)
end

return M
