-- A quiet workspace rail: editing mode, location, attention, then cursor position.
-- This module installs heirline and wires cache invalidation; the component
-- tree lives in sections.lua and the cached state in ai.lua/diagnostics.lua.
local M = {}
local ready = false

local ai = require("mayon.ui.statusline.ai")
local diagnostics = require("mayon.ui.statusline.diagnostics")

function M.ai_status()
	return ai.status()
end

function M.setup()
	if ready then
		return
	end
	ready = true
	require("mayon.config.loader").pack("heirline.nvim")
	local heirline = require("heirline")
	local utils = require("heirline.utils")

	local function setup_colors()
		local palette = require("mayon.generated.theme").palette
		return {
			bg = palette.bg,
			selection = palette.selection,
			purple = palette.blue,
			position_bg = palette.bg,
			fg = palette.fg,
			bright = palette.brightFg,
			gray = palette.muted,
			blue = palette.blue,
			cyan = palette.cyan,
			green = palette.green,
			accent = palette.muted,
			orange = palette.orange,
			red = palette.red,
			diag_warn = palette.yellow,
		}
	end

	local function redraw_status()
		vim.cmd("redrawstatus")
	end

	local StatusLines = require("mayon.ui.statusline.sections").build(redraw_status)
	heirline.setup({ statusline = StatusLines })
	heirline.load_colors(setup_colors())

	-- Event-driven cache invalidation: the Copilot pending count and the
	-- diagnostic counts recompute only when a relevant LSP/diagnostic event
	-- fires, never on every statusline redraw. Refresh the cache synchronously so
	-- an immediate redraw already sees the event, then schedule the repaint.
	local function refresh_state()
		ai.invalidate()
		diagnostics.refresh()
	end
	local state_group = vim.api.nvim_create_augroup("HeirlineState", { clear = true })
	vim.api.nvim_create_autocmd(
		{ "RecordingEnter", "RecordingLeave", "LspAttach", "LspDetach", "DiagnosticChanged", "BufEnter" },
		{
			group = state_group,
			callback = function()
				refresh_state()
				vim.schedule(redraw_status)
			end,
		}
	)
	vim.api.nvim_create_autocmd("LspRequest", {
		group = state_group,
		callback = function(ev)
			local data = ev.data or {}
			local request = data.request or {}
			local client = vim.lsp.get_client_by_id(data.client_id)
			if client and client.name == "copilot" and request.method == "textDocument/inlineCompletion" then
				ai.invalidate()
				vim.schedule(redraw_status)
			end
		end,
	})

	local cc_group = vim.api.nvim_create_augroup("HeirlineCodeCompanion", { clear = true })
	vim.api.nvim_create_autocmd("User", {
		group = cc_group,
		pattern = { "CodeCompanionRequestStarted", "CodeCompanionRequestFinished" },
		callback = function(args)
			ai.track(args)
			vim.cmd("redrawstatus")
		end,
	})
	vim.api.nvim_create_autocmd("User", {
		group = cc_group,
		pattern = { "CodeCompanionChatOpened", "CodeCompanionChatModel", "CodeCompanionChatDone" },
		callback = vim.schedule_wrap(redraw_status),
	})

	vim.api.nvim_create_autocmd("ColorScheme", {
		group = vim.api.nvim_create_augroup("Heirline", { clear = true }),
		-- Refresh after all theme adapters so cached Heirline colours see overrides.
		callback = vim.schedule_wrap(function()
			utils.on_colorscheme(setup_colors)
			vim.cmd.redrawstatus()
			vim.cmd.redrawtabline()
		end),
	})

	-- Seed the diagnostic cache once so the first render is correct before any
	-- DiagnosticChanged event fires.
	diagnostics.refresh()
end

return M
