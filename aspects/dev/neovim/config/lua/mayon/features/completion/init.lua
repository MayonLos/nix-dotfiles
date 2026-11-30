-- Native LSP completion for 0.12.6: the module umbrella.
--
-- The menu lifecycle lives in completion/menu.lua, the acceptance contract in
-- completion/accept.lua, the AI bridge in completion/ai.lua and the docs /
-- signature presentation in completion/ui.lua. This module keeps the public
-- function names and installs the insert-mode keymap contract.
local M = {}
local ready = false
local util = require("mayon.util")
local accept = require("mayon.features.completion.accept")
local ai = require("mayon.features.completion.ai")
local menu = require("mayon.features.completion.menu")
local ui = require("mayon.features.completion.ui")

M.tab = accept.tab
M.enter = accept.enter
M.attach = menu.attach
M.convert = menu.convert
M.snippet_complete = menu.snippet_complete
M.scroll = ui.scroll

function M.setup()
	if ready then
		return
	end
	ready = true
	vim.o.pumborder = util.border
	vim.o.pumblend = 0
	ui.setup()
	menu.setup()

	vim.keymap.set("i", "<C-Space>", function()
		if vim.fn.pumvisible() == 1 then
			return
		end
		local buf = vim.api.nvim_get_current_buf()
		menu.reset(buf)
		if vim.lsp.completion then
			vim.lsp.completion.get()
		end
	end, { desc = "Trigger Native Completion" })
	vim.keymap.set("i", "<C-y>", function()
		return "<C-y>"
	end, { expr = true, desc = "Accept Completion" })
	vim.keymap.set("i", "<CR>", function()
		local visible = vim.fn.pumvisible() == 1
		local selected = vim.fn.complete_info({ "selected" }).selected
		if visible and selected and selected >= 0 then
			return "<C-y>"
		end
		local pairs = package.loaded["nvim-autopairs"]
		return pairs and pairs.autopairs_cr() or M.enter(visible, selected)
	end, { expr = true, desc = "Accept Completion or Insert Newline" })
	vim.keymap.set("i", "<Tab>", function()
		return M.tab()
	end, { expr = true, desc = "Accept Completion, Jump Snippet, or AI" })
	vim.keymap.set("i", "<C-Right>", accept.accept_word, { expr = true, desc = "Accept AI Word" })
	vim.keymap.set("i", "<M-l>", accept.accept_word, { expr = true, desc = "Accept AI Word" })
	vim.keymap.set("i", "<M-]>", function()
		ai.step("next")
		return ""
	end, { expr = true, desc = "Show Next AI Completion" })
	vim.keymap.set("i", "<M-[>", function()
		ai.step("prev")
		return ""
	end, { expr = true, desc = "Show Prev AI Completion" })
	vim.keymap.set("i", "<C-]>", function()
		if ai_completion().dismiss() then
			return ""
		end
		return vim.api.nvim_replace_termcodes("<C-]>", true, false, true)
	end, { expr = true, desc = "Dismiss AI Completion" })
	vim.keymap.set("i", "<Esc>", function()
		if vim.fn.pumvisible() == 1 then
			menu.suppress(vim.api.nvim_get_current_buf())
			return "<C-e>"
		end
		if ai_completion().dismiss() then
			return ""
		end
		return vim.api.nvim_replace_termcodes("<Esc>", true, false, true)
	end, { expr = true, nowait = true, desc = "Close Completion or Exit Insert" })
	vim.keymap.set("i", "<S-Tab>", function()
		if vim.snippet.active({ direction = -1 }) then
			return "<Cmd>lua vim.snippet.jump(-1)<CR>"
		end
		return "<C-d>"
	end, { expr = true, desc = "Jump Back or Dedent" })
end

return M
