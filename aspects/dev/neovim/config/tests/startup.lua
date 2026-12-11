-- Run the complete production configuration with real Nix-pinned plugins.
assert(vim.v.errmsg == "", vim.v.errmsg)
assert(vim.g.mayon_config_loaded)
assert(vim.g.colors_name == "onedark")

-- loader.pack rejects names outside the Nix dependency map: the packaged
-- editor warns once and continues, while strict (development/test) mode raises
-- so a stale spec or feature call site cannot ship.
do
	local loader = require("mayon.config.loader")
	local original_strict = loader.strict
	local warnings = {}
	local notify = vim.notify
	vim.notify = function(message, level)
		warnings[#warnings + 1] = { message = tostring(message), level = level }
	end
	loader.strict = false
	loader.pack("mayon-not-a-plugin")
	vim.notify = notify
	assert(#warnings == 1, "unknown pack name should warn once: " .. vim.inspect(warnings))
	assert(warnings[1].level == vim.log.levels.WARN and warnings[1].message:find("mayon-not-a-plugin", 1, true))
	assert(not package.loaded["mayon-not-a-plugin"], "unknown pack must not be loaded")
	loader.strict = true
	local ok, err = pcall(loader.pack, "mayon-not-a-plugin")
	loader.strict = original_strict
	assert(
		not ok and tostring(err):find("mayon-not-a-plugin", 1, true),
		"strict loader.pack must reject unknown pack names"
	)
end

assert(not package.loaded.heirline, "empty startup must defer the full editing statusline")
local initial_rail = vim.api.nvim_eval_statusline(vim.o.statusline, { maxwidth = 120 }).str
assert(
	initial_rail:find("N", 1, true) and initial_rail:find("Quit", 1, true),
	"dashboard rail should keep a short mode and exit hint"
)
assert(
	not initial_rail:find("plugins", 1, true) and not initial_rail:find("ms", 1, true),
	"dashboard rail should omit runtime counters"
)
local palette = require("mayon.generated.theme").palette
assert(vim.api.nvim_get_hl(0, { name = "Normal", link = false }).bg == tonumber(palette.bg:sub(2), 16))
assert(vim.api.nvim_get_hl(0, { name = "Normal", link = false }).fg == tonumber(palette.brightFg:sub(2), 16))
assert(vim.api.nvim_get_hl(0, { name = "NormalFloat", link = false }).bg == tonumber(palette.bg:sub(2), 16))
assert(vim.api.nvim_get_hl(0, { name = "Pmenu", link = false }).bg == tonumber(palette.bg:sub(2), 16))
assert(vim.api.nvim_get_hl(0, { name = "PmenuSel", link = false }).bg == tonumber(palette.selection:sub(2), 16))
for _, name in ipairs({ "DiffAdd", "DiffChange", "DiffText", "DiffDelete" }) do
	local highlight = vim.api.nvim_get_hl(0, { name = name, link = false })
	assert(highlight.bg and highlight.fg == tonumber(palette.brightFg:sub(2), 16), "invalid diff highlight: " .. name)
end
assert(vim.api.nvim_get_hl(0, { name = "Visual", link = false }).fg == tonumber(palette.brightFg:sub(2), 16))
assert(
	vim.api.nvim_get_hl(0, { name = "Visual", link = false }).bg
		== tonumber(require("mayon.ui.theme").blend(palette.blue, palette.bg, 0.10):sub(2), 16)
)
assert(vim.o.guicursor:find("n:block-Cursor", 1, true))
assert(vim.o.guicursor:find("i-ci:ver25-Cursor", 1, true))
assert(vim.o.guicursor:find("r-cr-o:hor20-Cursor", 1, true))
assert(vim.api.nvim_get_hl(0, { name = "LineNr", link = false }).fg == tonumber(palette.border:sub(2), 16))
assert(vim.api.nvim_get_hl(0, { name = "@keyword.function", link = false }).fg == tonumber(palette.blue:sub(2), 16))
assert(vim.wo.number and not vim.wo.relativenumber and vim.wo.cursorline and vim.wo.wrap)
assert(
	vim.o.laststatus == 3 and vim.o.showtabline == 0,
	vim.inspect({
		showtabline = vim.o.showtabline,
		ft = vim.bo.filetype,
		name = vim.api.nvim_buf_get_name(0),
	})
)
assert(
	vim.o.winbar == "" and not package.loaded["mayon.ui.tabline"],
	"empty startup must defer the document header until UIEnter"
)
assert(vim.opt.listchars:get().tab == "  ", "tab indentation must stay invisible")
-- Exercise the terminal lifecycle without a host TTY or changing its colors.
do
	local terminal = require("mayon.ui.terminal")
	local sent, old_send, old_uis, old_tmux = {}, vim.api.nvim_ui_send, vim.api.nvim_list_uis, vim.env.TMUX
	vim.api.nvim_ui_send = function(value)
		sent[#sent + 1] = value
	end
	vim.api.nvim_list_uis = function()
		return { { stdout_tty = true } }
	end
	vim.env.TMUX = nil
	local function event(name, data)
		vim.api.nvim_exec_autocmds(name, { group = "MayonTerminalBackground", data = data })
	end
	event("UIEnter")
	assert(sent[#sent] == "\27]11;?\27\\")
	event("TermResponse", { sequence = "\27]11;rgb:1212/3434/5656\27\\" })
	local synced = "\27]11;" .. palette.bg .. "\27\\"
	assert(sent[#sent] == synced, "OSC 11 did not synchronize Normal")
	event("ColorScheme")
	assert(sent[#sent] == synced)
	event("VimSuspend")
	assert(sent[#sent] == "\27]11;rgb:1212/3434/5656\27\\", "suspend lost the original background")
	event("VimResume")
	assert(sent[#sent] == synced)
	event("VimLeavePre")
	assert(sent[#sent] == "\27]11;rgb:1212/3434/5656\27\\")
	vim.env.TMUX = "/isolated-test,1,0"
	event("VimResume")
	assert(sent[#sent] == "\27Ptmux;" .. synced:gsub("\27", "\27\27") .. "\27\\", "tmux must escape every ESC")
	event("VimLeavePre")
	terminal.setup()
	event("UIEnter")
	assert(sent[#sent] == "\27]11;?\27\\", "tmux queries must reach its response router without DCS wrapping")
	event("TermResponse", { sequence = "\27]11;rgb:1212/3434/5656\27\\" })
	assert(sent[#sent] == "\27Ptmux;" .. synced:gsub("\27", "\27\27") .. "\27\\")
	event("VimLeavePre")
	vim.env.TMUX = nil
	terminal.setup()
	event("UIEnter")
	assert(
		vim.wait(300, function()
			return sent[#sent] == synced
		end, 10),
		"a terminal without OSC queries must still synchronize"
	)
	event("VimLeavePre")
	assert(sent[#sent] == "\27]111\27\\", "unknown original background must reset to the terminal default")
	terminal.setup()
	event("UIEnter")
	assert(vim.wait(300, function()
		return sent[#sent] == synced
	end, 10))
	event("TermResponse", { sequence = "\27]11;rgb:aaaa/bbbb/cccc\27\\" })
	event("VimLeavePre")
	assert(sent[#sent] == "\27]11;rgb:aaaa/bbbb/cccc\27\\", "late terminal replies must retain the original background")
	vim.api.nvim_list_uis = function()
		return { { stdout_tty = false } }
	end
	local count = #sent
	event("UIEnter")
	event("ColorScheme")
	event("VimLeavePre")
	assert(#sent == count, "external UIs must not receive terminal escapes")
	vim.api.nvim_ui_send, vim.api.nvim_list_uis, vim.env.TMUX = old_send, old_uis, old_tmux
	terminal.setup()
end
for _, provider in ipairs({ "python3", "ruby", "node", "perl" }) do
	assert(vim.g["loaded_" .. provider .. "_provider"] == 0)
end
for _, name in ipairs({
	"CodeCompanion",
	"CodeCompanionChat",
	"Oil",
	"GrugFar",
	"CodeDiff",
	"Trouble",
	"Urls",
	"UrlsBuffer",
	"ImagePreview",
}) do
	assert(vim.fn.exists(":" .. name) == 2, "missing command: " .. name)
end
for _, module in ipairs({
	"codecompanion",
	"codediff",
	"lazydev",
	"oil",
	"copilot",
	"minuet",
	"edgy",
	"smart-splits",
}) do
	assert(not package.loaded[module], module .. " was eagerly loaded")
end
for _, module in ipairs({
	"vim.lsp",
	"snacks.explorer.actions",
	"snacks.explorer.tree",
	"snacks.git",
	"nvim-web-devicons",
	"mayon.features.sessions",
	"mayon.features.urls",
	"mayon.features.fileops",
	"mayon.ui.dashboard",
	"snacks.dashboard",
}) do
	assert(not package.loaded[module], module .. " was eagerly loaded")
end
assert(vim.fn.exists(":FzfLua") == 0 and not package.loaded.ufo)

-- A real UI attaches right after the first frame: the deferred tabline, the
-- full statusline and the User MayonVeryLazy plugins install then.
vim.api.nvim_exec_autocmds("UIEnter", {})
vim.wait(300)
assert(vim.o.tabline ~= "", "UIEnter must install the document header")
assert(package.loaded["mayon.ui.tabline"], "UIEnter must load the document header module")
assert(package.loaded.heirline and package.loaded["mayon.ui.statusline"], "UIEnter must install the full statusline")
require("mayon.ui.tabline").refresh()
assert(vim.o.showtabline == 0, "the dashboard must keep the document header hidden")
assert(vim.o.winbar == "", "the dashboard must not gain a document winbar")
-- A special UI FileType must not initialize language services.
vim.bo.buftype = "nofile"
vim.bo.filetype = "snacks_dashboard"
assert(not package.loaded["vim.lsp"], "dashboard FileType must not initialize LSP")
vim.bo.filetype = ""
vim.bo.buftype = ""
-- Restore through the initially lazy mapping, before any file has been read.
local session_dir = vim.fn.stdpath("state") .. "/sessions"
vim.fn.mkdir(session_dir, "p")
local session_fixture = session_dir .. "/lazy-restore.vim"
vim.fn.writefile({ "let g:mayon_lazy_session_restored = 1" }, session_fixture)
vim.fn.maparg("<leader>pl", "n", false, true).callback()
assert(vim.g.mayon_lazy_session_restored == 1, "lazy session mapping did not restore the last session")
assert(package.loaded["mayon.features.sessions"], "session implementation must load at the restore entry point")
vim.fn.delete(session_fixture)
-- The LSP graph starts with the first document whose filetype has a configured
-- server; a plain text buffer keeps it lazy (see plugins/languages.lua).
vim.bo.filetype = "lua"
assert(package.loaded["vim.lsp"], "LSP core should load on the first language document")
assert(not vim.lsp.inlay_hint.is_enabled({ bufnr = 0 }), "inlay hints should start disabled")
require("lz.n").trigger_load("nvim-treesitter")
assert(not package.loaded["blink.cmp"] and not package.loaded.copilot)
assert(vim.opt.completeopt:get() and vim.tbl_contains(vim.opt.completeopt:get(), "noselect"))
-- Nvim 0.13 UI options: previews float with the shared border and EOF keeps
-- the cursor centered instead of pinning it above scrolloff lines.
assert(vim.o.previewpopup == "height:10,width:60", "preview windows should be floats")
assert(vim.o.scrolloffpad == 1, "scrolloff should be allowed to center at EOF")
assert(package.loaded["vim._core.ui2"])
assert(require("mayon.lsp.servers").servers.ruff, "Ruff LSP missing")
for _, lang in ipairs({ "lua", "nix", "javascript", "tsx", "cpp", "matlab", "latex", "markdown", "markdown_inline" }) do
	assert(pcall(vim.treesitter.language.add, lang), "missing parser: " .. lang)
end
local before = #vim.api.nvim_get_autocmds({})
dofile(vim.env.NVIM_CONFIG_DIR .. "/init.lua")
assert(#vim.api.nvim_get_autocmds({}) == before, "configuration loaded twice")
local snacks = require("snacks")
assert(snacks.config.explorer.enabled and snacks.config.notifier.enabled)
assert(snacks.config.dashboard.enabled)
assert(not vim.tbl_contains(snacks.config.image.formats, "pdf"), "PDF has two owners")
local db = require("snacks.picker.util.db")
local sqlite = db.new(vim.fn.tempname() .. ".sqlite3", "string")
sqlite:set("fixture", "known value")
assert(sqlite:get("fixture") == "known value")
sqlite:close()
local urls = require("mayon.features.urls").scan("[中文](https://example.com/a)，说明")
assert(#urls == 1 and urls[1].url == "https://example.com/a")
assert(vim.v.errmsg == "", vim.v.errmsg)
print("Production editor, real plugins, SQLite and single entry point passed")
