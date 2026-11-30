-- Insert-mode acceptance contract: Tab/Enter/snippet/AI precedence is decided
-- here once, so the keymap layer only returns the resulting keys.
local M = {}
local ai = require("mayon.features.completion.ai")

function M.tab()
	if vim.fn.pumvisible() == 1 then
		local selected = vim.fn.complete_info({ "selected" }).selected
		return selected ~= nil and selected >= 0 and "<C-y>" or "<C-n><C-y>"
	end
	if vim.snippet.active({ direction = 1 }) then
		return "<Cmd>lua vim.snippet.jump(1)<CR>"
	end
	if ai.accept() then
		return ""
	end
	return "<Tab>"
end

function M.enter(menu_visible, selected)
	if menu_visible and selected ~= nil and selected >= 0 then
		return "<C-y>"
	end
	return "<CR>"
end

function M.accept_word()
	if ai.accept_word() then
		return ""
	end
	return vim.api.nvim_replace_termcodes("<C-Right>", true, false, true)
end

return M
