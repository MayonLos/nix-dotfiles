-- Diagnostic counts for the statusline rail. The cache is refreshed on LSP and
-- DiagnosticChanged events instead of being recomputed on every redraw.
local M = {}

local diag_cache = { errors = 0, warnings = 0 }

function M.counts()
	return diag_cache
end

function M.refresh()
	local errors, warnings = 0, 0
	for _, diagnostic in ipairs(vim.diagnostic.get(0)) do
		if diagnostic.severity == vim.diagnostic.severity.ERROR then
			errors = errors + 1
		elseif diagnostic.severity == vim.diagnostic.severity.WARN then
			warnings = warnings + 1
		end
	end
	diag_cache = { errors = errors, warnings = warnings }
end

-- Compact severity markers: warnings first, then errors, no message text.
M.Diagnostic = {
		condition = function()
			return diag_cache.errors > 0 or diag_cache.warnings > 0
		end,
		{
			condition = function()
				return diag_cache.warnings > 0
			end,
			provider = function()
				return "▲" .. diag_cache.warnings .. " "
			end,
			hl = { fg = "diag_warn" },
		},
		{
			condition = function()
				return diag_cache.errors > 0
			end,
			provider = function()
				return "●" .. diag_cache.errors .. " "
			end,
			hl = { fg = "red" },
		},
		update = { "DiagnosticChanged", "BufEnter" },
	}

return M
