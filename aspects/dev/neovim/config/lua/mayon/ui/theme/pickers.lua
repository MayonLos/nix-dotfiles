-- Picker, explorer and Flash surfaces: Snacks picker rows/preview, the dashboard,
-- the outline/file-tree accents and search jump labels.
local M = {}

function M.apply(ctx)
	local c = ctx.palette
	local set = ctx.set
	local blend = ctx.blend
	set("MayonExplorerFile", { fg = c.fg })
	set("MayonExplorerTitle", { fg = c.muted, bg = c.bg })
	set("MayonExplorerDirectory", { fg = c.fg, bg = c.bg })
	set("MayonIndentGuide", { fg = blend(c.border, c.bg, 0.16) })
	set("MayonIndentScope", { fg = blend(c.border, c.bg, 0.34) })

	set("SnacksPickerListCursorLine", { bg = c.selection })
	set("SnacksPickerPreview", { fg = c.brightFg, bg = c.bg })
	set("SnacksPickerDimmed", { fg = blend(c.muted, c.bg, 0.5) })
	set("MayonCompletionRail", { fg = c.blue, bg = c.selection })
	set("MayonPreviewLine", { bg = blend(c.blue, c.bg, 0.12) })
	for name, spec in pairs({
		SnacksPickerPrompt = { fg = c.blue, bold = true },
		SnacksPickerMatch = { fg = c.blue, bold = true },
		MayonPickerRail = { fg = c.blue, bg = c.selection },
		MayonPickerSource = { fg = c.brightFg, bg = c.bg },
		MayonPickerRange = { fg = c.muted, bg = c.bg },
		MayonPickerCount = { fg = c.muted, bg = c.bg },
		SnacksPickerRow = { fg = c.border },
		SnacksPickerCol = { fg = c.border },
		SnacksPickerFile = { fg = c.brightFg },
		SnacksPickerTotals = { fg = c.muted },
		FlashLabel = { fg = c.bg, bg = c.blue, bold = true },
		FlashMatch = { fg = c.blue, bg = c.selection },
		FlashCurrent = { fg = c.brightFg, bg = c.selection, bold = true },
	}) do
		set(name, spec)
	end
	return {
		SnacksPickerNormal = "MayonPopup",
		SnacksPicker = "MayonPopup",
		SnacksPickerList = "MayonPopup",
		SnacksPickerBorder = "MayonPopupBorder",
		SnacksPickerTitle = "FloatTitle",
		SnacksPickerInput = "MayonPopup",
		SnacksPickerInputBorder = "MayonPopupBorder",
		SnacksPickerBoxBorder = "MayonPopupBorder",
		SnacksPickerBox = "MayonPopup",
		SnacksPickerPreviewBorder = "MayonPopupBorder",
		SnacksPickerPreviewCursorLine = "MayonPreviewLine",
		SnacksPickerDirectory = "MayonExplorerDirectory",
		SnacksPickerTree = "MayonIndentGuide",
		SnacksDashboardNormal = "Normal",
		SnacksDashboardHeader = "MayonDashboardBlue",
		SnacksDashboardFooter = "MayonDashboardMuted",
		SnacksDashboardKey = "MayonDashboardCyan",
		SnacksDashboardTitle = "MayonDashboardBlue",
		SnacksDashboardDesc = "MayonMuted",
		SnacksDashboardFile = "MayonDashboardCyan",
		SnacksDashboardIcon = "MayonDashboardCyan",
		SnacksDashboardSpecial = "MayonDashboardCyan",
		SnacksDashboardDir = "MayonDashboardBlue",
		SnacksPickerGitStatusModified = "MayonStatusChanged",
	}
end

return M
