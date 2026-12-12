-- Layout skeleton: smart-splits and the outline window. The former Edgy
-- side/bottom panel wrapper was removed: Trouble owns its bottom split, Snacks
-- terminals stay floats and the outline opens as a normal right split, so no
-- edgebar layer is needed.
-- smart-splits reads this global before its module is loaded and marks the
-- active tmux pane as a Neovim pane for the companion tmux bindings.
vim.g.smart_splits_multiplexer_integration = vim.env.TMUX and "tmux" or false

local util = require("mayon.util")

-- Single owner of the AI side panel width. The CodeCompanion chat itself is a
-- fixed float, but a non-floating codecompanion/panel split can still be
-- opened by plugins or tests; keep its width proportional on terminal resize.
local function ai_panel_width()
	return math.max(36, math.floor(vim.o.columns * 0.38))
end

local function fit_ai_panels()
	local ai_panels = require("mayon.ui.panels.ai")
	for _, win in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
		local buf = vim.api.nvim_win_get_buf(win)
		if vim.api.nvim_win_get_config(win).relative == "" and ai_panels.is_panel(buf) then
			vim.api.nvim_win_set_width(win, ai_panel_width())
		end
	end
end

-- Register while the spec file is required during bootstrap: the former Edgy
-- VeryLazy hook used to own this autocmd, but the fit is layout support and
-- must not load the AI panel UI at startup.
vim.api.nvim_create_autocmd({ "VimResized", "TabEnter" }, {
	group = vim.api.nvim_create_augroup("MayonAIPanelWidth", { clear = true }),
	callback = fit_ai_panels,
})

local function setup_smart_splits()
	local splits = require("smart-splits")
	splits.setup({ move = { at_edge = "stop" } })
	for _, spec in ipairs({
		{ "<C-h>", splits.move_cursor_left, "Focus Left Window or Tmux" },
		{ "<C-j>", splits.move_cursor_down, "Focus Lower Window or Tmux" },
		{ "<C-k>", splits.move_cursor_up, "Focus Upper Window or Tmux" },
		{ "<C-l>", splits.move_cursor_right, "Focus Right Window or Tmux" },
		{ "<A-h>", splits.resize_left, "Resize Window Left" },
		{ "<A-j>", splits.resize_down, "Resize Window Down" },
		{ "<A-k>", splits.resize_up, "Resize Window Up" },
		{ "<A-l>", splits.resize_right, "Resize Window Right" },
	}) do
		vim.keymap.set("n", spec[1], spec[2], { desc = spec[3], silent = true })
	end
end

local smart_split_keys = {
	{ "<C-h>", desc = "Focus Left Window or Tmux" },
	{ "<C-j>", desc = "Focus Lower Window or Tmux" },
	{ "<C-k>", desc = "Focus Upper Window or Tmux" },
	{ "<C-l>", desc = "Focus Right Window or Tmux" },
	{ "<A-h>", desc = "Resize Window Left" },
	{ "<A-j>", desc = "Resize Window Down" },
	{ "<A-k>", desc = "Resize Window Up" },
	{ "<A-l>", desc = "Resize Window Right" },
}

return {
	{
		-- The outline is manual-only. Loading Aerial with the first document
		-- paid for a plugin nothing opened; the toggle keys load it on demand.
		"aerial.nvim",
		keys = { { "<leader>o", desc = "Toggle Symbol Outline", silent = true } },
		after = function()
			local outline = require("mayon.ui.outline")
			require("aerial").setup({
				-- lz.n already deferred the plugin until a document exists.
				lazy_load = false,
				layout = {
					default_direction = "right",
					placement = "window",
					min_width = 26,
					max_width = 30,
					resize_to_content = false,
				},
				attach_mode = "window",
				close_automatic_events = {},
				show_guides = false,
				filter_kind = false,
				highlight_mode = "full_width",
				highlight_closest = true,
				-- The workbench owns opening; the outline is manual-only.
				open_automatic = false,
			})
			-- The first outline command can arrive before Aerial's own attach
			-- hook ran, so complete its deferred configuration synchronously.
			require("aerial").sync_load()
			outline.setup()
		end,
	},
	{
		"smart-splits.nvim",
		keys = smart_split_keys,
		event = "User MayonVeryLazy",
		after = setup_smart_splits,
	},
}
