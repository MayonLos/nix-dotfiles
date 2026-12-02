-- Heirline component tree for the workspace rail: mode, location, attention,
-- cursor position and the special tool/AI/dashboard surfaces. Built on demand by
-- statusline/init.lua after the heirline payload is packed.
local M = {}
local conditions = require("heirline.conditions")
local utils = require("heirline.utils")
local text = require("mayon.ui.text")
local diagnostics = require("mayon.ui.statusline.diagnostics")
local ai = require("mayon.ui.statusline.ai")

function M.build(redraw_status)
	local Space = { provider = " " }
	local Align = { provider = "%=" }

	-- Mode colors come from the theme's single palette-backed definition. Block
	-- and select modes have no printable first byte, so name their letters here.
	local mode_letters = {
		["\22"] = "V",
		["\19"] = "S",
		["!"] = "!",
		t = "T",
		r = "P",
	}
	local function mode_letter(mode)
		local first = mode:sub(1, 1)
		return mode_letters[first] or first:upper()
	end
	local function mode_color(mode)
		return require("mayon.ui.theme").mode_color(mode)
	end
	local ViMode = {
		{
			provider = "●",
			hl = function(self)
				return { fg = mode_color(self.mode) }
			end,
		},
		{
			provider = function(self)
				return " " .. mode_letter(self.mode) .. " "
			end,
			hl = function(self)
				return { fg = mode_color(self.mode) }
			end,
		},
	}
	ViMode.init = function(self)
		self.mode = vim.fn.mode(1)
	end
	ViMode.update = {
		"ModeChanged",
		pattern = "*:*",
		callback = vim.schedule_wrap(redraw_status),
	}

	local FileNameBlock = {
		init = function(self)
			self.filename = vim.api.nvim_buf_get_name(0)
		end,
	}
	local FileName = {
		provider = function(self)
			if self.filename == "" then
				return "[No Name]"
			end
			return text.fit(vim.fn.fnamemodify(self.filename, ":~:."), math.max(5, math.floor(vim.o.columns * 0.50)))
		end,
		-- The current document is the rail's primary label: bright ink plus
		-- weight, while the surrounding chrome stays secondary.
		hl = { fg = "bright", bold = true },
	}
	local FileIcon = {
		init = function(self)
			self.filename = vim.api.nvim_buf_get_name(0)
			self.file_icon, self.file_icon_hl = require("mayon.ui.icons").get(self.filename)
		end,
		provider = function(self)
			return self.file_icon
		end,
		hl = function(self)
			return self.file_icon_hl
		end,
	}
	local CompactFileName = {
		init = function(self)
			self.filename = vim.api.nvim_buf_get_name(0)
		end,
		{
			init = function(self)
				self.file_icon, self.file_icon_hl = require("mayon.ui.icons").get(self.filename)
			end,
			provider = function(self)
				return self.file_icon
			end,
			hl = function(self)
				return self.file_icon_hl
			end,
		},
		{
			provider = function(self)
				if self.filename == "" then
					return "[No Name]"
				end
				return text.fit(vim.fn.fnamemodify(self.filename, ":t"), vim.o.columns < 50 and 4 or 6)
			end,
			hl = { fg = "bright", bold = true },
		},
	}
	local FileFlags = {
		{
			condition = function()
				return vim.bo.modified
			end,
			provider = " [+]",
			hl = { fg = "orange" },
		},
		{
			condition = function()
				return not vim.bo.modifiable or vim.bo.readonly
			end,
			provider = " RO",
			hl = { fg = "orange" },
		},
	}
	FileNameBlock = utils.insert(FileNameBlock, FileIcon, FileName, { provider = "%<" })

	local Diagnostics = diagnostics.Diagnostic

	local Recording = {
		condition = function()
			return vim.fn.reg_recording() ~= ""
		end,
		provider = function()
			return "● REC @" .. vim.fn.reg_recording() .. " "
		end,
		hl = { fg = "red", bold = true },
	}

	-- One search-count implementation; see extras.lua's removal in the report.
	local function searchcount_string()
		if vim.v.hlsearch == 0 then
			return ""
		end
		local ok, count = pcall(vim.fn.searchcount, { maxcount = 999, timeout = 20 })
		if not ok or not count.total or count.total == 0 then
			return ""
		end
		if count.incomplete == 1 then
			return "[…] "
		end
		return "[" .. count.current .. "/" .. count.total .. (count.incomplete == 2 and "+" or "") .. "] "
	end
	local SearchCount = {
		condition = function()
			return vim.o.columns >= 80 and vim.v.hlsearch == 1
		end,
		provider = function()
			return searchcount_string()
		end,
		hl = { fg = "fg" },
	}

	local Encoding = {
		condition = function()
			return vim.o.columns >= 120
		end,
		provider = function()
			return " "
				.. (vim.bo.fileencoding ~= "" and vim.bo.fileencoding:upper() or "UTF-8")
				.. " "
				.. (vim.bo.fileformat == "dos" and "CRLF" or "LF")
				.. " "
		end,
		hl = { fg = "gray" },
	}

	local Ruler = {
		{
			provider = function()
				return " %l:%v %p%% "
			end,
			hl = { fg = "gray" },
		},
	}

	local AI = {
		init = function(self)
			self.ai = ai.status()
		end,
		provider = function(self)
			local state = self.ai
			local name = ({ copilot = "Copilot", deepseek = "DeepSeek", off = "AI off" })[state.provider]
				or state.provider
			if state.provider == "deepseek" and (not vim.env.DEEPSEEK_API_KEY or vim.env.DEEPSEEK_API_KEY == "") then
				name = "DeepSeek key?"
			end
			local busy = state.completion_generating and " …" or ""
			local cc = state.codecompanion_generating and " · CC …"
				or (state.codecompanion_enabled and " · CC" or "")
			return " " .. name .. busy .. cc .. " "
		end,
		hl = function(self)
			local state = self.ai
			if state.completion_generating or state.codecompanion_generating then
				return { fg = "blue" }
			end
			return { fg = state.provider == "copilot" and "green" or state.provider == "off" and "gray" or "cyan" }
		end,
	}

	local Debug = {
		provider = function()
			local debug = package.loaded["mayon.features.debug"]
			return debug and debug.state ~= "" and ("  " .. debug.state .. " ") or ""
		end,
		hl = { fg = "gray" },
	}

	local DefaultStatusline = {
		ViMode,
		{ provider = " │ ", hl = { fg = "gray" } },
		{ flexible = 3, FileNameBlock, CompactFileName, {} },
		FileFlags,
		{
			provider = function()
				return "  │ "
			end,
			hl = { fg = "gray" },
		},
		Diagnostics,
		Align,
		Recording,
		Debug,
		SearchCount,
		AI,
		{
			condition = function()
				return vim.o.columns >= 120
			end,
			Encoding,
		},
		Ruler,
	}

	local SpecialStatusline = {
		condition = function()
			return conditions.buffer_matches({
				buftype = { "nofile", "prompt", "help", "quickfix", "terminal" },
				filetype = { "^git.*", "fugitive", "fzf", "qf", "oil" },
			})
		end,
		ViMode,
		Space,
		{
			provider = function()
				local ft = vim.bo.filetype
				if ft:match("^snacks_picker") then
					for _, picker in ipairs(require("snacks").picker.get()) do
						for _, part in ipairs({ "list", "input", "preview" }) do
							local pane = picker[part]
							if pane and pane.win and pane.win.win == vim.api.nvim_get_current_win() then
								if picker.opts.source == "explorer" then
									return " explorer "
								end
								local title = picker.opts.title or picker.opts.source or "Search"
								return " " .. text.fit(title:gsub("_", " "):gsub("^%l", string.upper), 28) .. " "
							end
						end
					end
					return " Files & search "
				end
				if ft == "oil" then
					local path = require("oil").get_current_dir() or "Directory"
					return " "
						.. text.fit(vim.fn.fnamemodify(path, ":~:."), math.max(12, math.floor(vim.o.columns * 0.5)))
						.. " "
				end
				local names = {
					help = "Help",
					qf = "Quickfix",
					terminal = "Terminal",
					grug_far = "Search & replace",
					["dap-view"] = "Debug",
					["dap-repl"] = "Debug REPL",
				}
				local name = names[ft] or names[vim.bo.buftype] or (ft ~= "" and ft:gsub("_", " ") or "Tools")
				return " " .. text.fit(name, 28) .. " "
			end,
			hl = { fg = "fg", bold = true },
		},
		Align,
		Debug,
		Ruler,
	}

	local function IsCodeCompanion()
		return package.loaded.codecompanion and vim.bo.filetype == "codecompanion"
	end
	local function cc_stat(icon, key)
		return {
			condition = function(self)
				return (self.meta[key] or 0) > 0
			end,
			provider = function(self)
				return " " .. icon .. " " .. self.meta[key] .. " "
			end,
			hl = { fg = "gray" },
		}
	end
	local CodeCompanionStatusline = {
		condition = IsCodeCompanion,
		init = function(self)
			self.meta = (_G.codecompanion_chat_metadata or {})[vim.api.nvim_get_current_buf()] or {}
		end,
		ViMode,
		Space,
		{
			provider = function(self)
				local a = self.meta.adapter
				return "󰚩 " .. text.fit((a and a.name) or "CodeCompanion", 24) .. " "
			end,
			hl = { fg = "accent", bold = true },
		},
		Align,
		cc_stat("Σ", "tokens"),
		cc_stat("⟳", "cycles"),
		cc_stat("⧉", "context_items"),
		cc_stat("⚒", "tools"),
		Ruler,
	}

	local DashboardStatusline = {
		condition = function()
			return vim.bo.filetype == "snacks_dashboard"
		end,
		ViMode,
		{ provider = "  dashboard", hl = { fg = "gray" } },
		Align,
		{ provider = "q Quit ", hl = { fg = "gray" } },
	}

	local StatusLines = {
		hl = function()
			return conditions.is_active() and "StatusLine" or "StatusLineNC"
		end,
		fallthrough = false,
		DashboardStatusline,
		CodeCompanionStatusline,
		SpecialStatusline,
		DefaultStatusline,
	}

	return StatusLines
end

return M
