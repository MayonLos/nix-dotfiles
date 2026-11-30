-- The AI ghost-text owner (Copilot / DeepSeek) is consumed through this single
-- bridge so the menu, acceptance and keymap layers never hard-wire the AI module.
local M = {}

local ai
function M.get()
	if not ai then
		ai = require("mayon.features.ai_completion")
	end
	return ai
end

function M.accept()
	return M.get().accept()
end

function M.accept_word()
	return M.get().accept_word()
end

function M.step(direction)
	M.get().step(direction)
end

function M.dismiss()
	return M.get().dismiss()
end

return M
