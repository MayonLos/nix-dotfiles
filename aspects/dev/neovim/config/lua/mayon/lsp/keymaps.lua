-- LSP keymaps: buffer-local navigation created on attach plus the global
-- lifecycle maps. Native 0.12 defaults (grn/gra/gri/grt/grr/gO/<C-s>) stay the
-- single owner for their actions; only grr and K are intentionally overridden.
local M = {}
local util = require("mayon.util")

local function map(bufnr, lhs, rhs, desc)
	vim.keymap.set("n", lhs, rhs, { buffer = bufnr, desc = desc, silent = true })
end

local function signature()
	local opts = require("mayon.ui.floats").options("signature", { border = util.border })
	vim.lsp.buf.signature_help(opts)
end

local function source_header()
	local client = vim.lsp.get_clients({ bufnr = 0, name = "clangd" })[1]
	if not client then
		vim.notify("clangd not attached", vim.log.levels.WARN)
		return
	end
	local params = vim.lsp.util.make_text_document_params(0)
	client:request("textDocument/switchSourceHeader", params, function(err, result)
		if err or not result then
			vim.notify("clangd: no matching source/header", vim.log.levels.WARN)
			return
		end
		vim.cmd.edit(vim.fn.fnameescape(vim.uri.to_fname(result)))
	end, 0)
end

function M.attach(bufnr)
	map(bufnr, "gd", vim.lsp.buf.definition, "Jump to Definition")
	-- Native grr opens the quickfix list; this config previews through Snacks.
	map(bufnr, "grr", function()
		Snacks.picker.lsp_references()
	end, "Find References Preview")
	map(bufnr, "gK", signature, "Show Signature Help")
	map(bufnr, "gD", vim.lsp.buf.declaration, "Jump to Declaration")
	map(bufnr, "grt", vim.lsp.buf.type_definition, "Jump to Type Definition")
	map(bufnr, "gi", vim.lsp.buf.implementation, "Jump to Implementation")
	map(bufnr, "K", function()
		local opts = require("mayon.ui.floats").options("hover", { border = util.border })
		vim.lsp.buf.hover(opts)
	end, "Show Hover Documentation")
	map(bufnr, "grx", vim.lsp.codelens.run, "Run Code Lens")
end

function M.setup()
	vim.keymap.set("n", "<leader>uL", function()
		vim.lsp.codelens.enable(not vim.lsp.codelens.is_enabled({ bufnr = 0 }), { bufnr = 0 })
	end, { desc = "Toggle Code Lens", silent = true })
	vim.keymap.set("n", "<leader>ch", source_header, { desc = "Switch Source and Header", silent = true })
	-- Native `:lsp restart` without names restarts only the clients attached to
	-- the current buffer and re-attaches their buffers; no FileType re-trigger.
	vim.keymap.set("n", "<leader>lr", function()
		if #vim.lsp.get_clients({ bufnr = 0 }) > 0 then
			vim.cmd("lsp restart")
		end
	end, { desc = "Restart Language Server", silent = true })
end

return M
