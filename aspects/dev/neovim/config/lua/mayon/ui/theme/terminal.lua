-- Terminal ANSI colors. The palette ships as generated data, so \`:terminal\` and
-- shell TUIs use the same One Dark ANSI table as the rest of the editor.
local M = {}

function M.apply_ansi(ansi)
	for index, color in ipairs(ansi) do
		vim.g["terminal_color_" .. (index - 1)] = color
	end
end

return M
