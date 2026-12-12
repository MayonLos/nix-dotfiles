-- Headless health contract: load every configured plugin, run :checkhealth,
-- then classify the report explicitly. The build/CI environment is not a
-- desktop session, so a few environment-only reports are accepted by exact
-- pattern; every other ERROR fails. WARNING lines must match the documented
-- accepted set (kept in sync with aspects/dev/neovim/README.md) so a new warning
-- fails the check instead of silently expanding the baseline.
--
-- Accepted sandbox ERRORs (headless build sandbox, no terminal/display/tools):
--   kitty graphics, img-clip's OS/display detection, Snacks image tool probes.
local sandbox_errors = {
	{ pattern = "kitty graphics protocol", reason = "headless: no graphics client" },
	{ pattern = "Operating system is not supported", reason = "headless: no display server" },
	{ pattern = "None of the tools found: 'kitty'", reason = "headless: no terminal emulator" },
	{ pattern = "None of the tools found: 'magick', 'convert'", reason = "sandbox: no image tools" },
	{ pattern = "`magick` is required to convert images", reason = "sandbox: no image tools" },
	{ pattern = "Tool not found: 'gs'", reason = "sandbox: no ghostscript" },
	{ pattern = "Graphics protocol", reason = "headless: no terminal UI graphics" },
	{ pattern = "`unzip` executable not found", reason = "sandbox: host PATH provides unzip" },
}

-- Accepted WARNING set; mirrors the README accepted-health-warnings list. These
-- are host-level observations that are expected for this configuration.
local accepted_warnings = {
	-- Optional document/search tools intentionally not installed.
	"markitdown not found",
	"ast%-grep: not found",
	-- The first document path deliberately skips the dashboard; headless also
	-- reports that it did not open.
	"dashboard did not open",
	-- devicons is the selected icon provider; mini.icons is not installed.
	"|mini%.icons| is not installed",
	-- plenary.nvim (pinned by nixpkgs 26.11) still calls the deprecated
	-- vim.F.if_nil; the API remains functional in 0.13.
	"vim.F.if_nil is deprecated",
}

-- Warnings that only the headless build sandbox produces: no host tools, no
-- clipboard/display, no HM-managed init.lua. They are not configuration defects
-- and are only accepted when no UI is attached.
local sandbox_warnings = {
	"google-java-format unavailable",
	"`gs` is required to render PDF files",
	"Missing user config file",
	"vim.ui.open: no handler found",
	"'docker-langserver' is not executable",
	"'matlab-ls' is not executable",
	"No clipboard tool found",
	"ssh not found",
	-- opencode.nvim reports its build commit only inside a Git checkout; the
	-- check sandbox runs from a plain build directory.
	"opencode.nvim git commit",
}

vim.api.nvim_exec_autocmds("UIEnter", {})
vim.api.nvim_exec_autocmds("BufReadPre", {})
vim.bo.filetype = "text"
require("lz.n").trigger_load("nvim-treesitter")
vim.api.nvim_exec_autocmds("User", { pattern = "MayonVeryLazy" })
local plugins = {}
for _, domain in ipairs({
	"snacks",
	"completion",
	"languages",
	"lua",
	"treesitter",
	"editing",
	"formatting",
	"lint",
	"git",
	"navigation",
	"utility",
	"markdown",
	"ai",
	"decorations",
	"layout",
}) do
	for _, spec in ipairs(require("mayon.plugins." .. domain)) do
		if spec.enabled ~= false then
			plugins[#plugins + 1] = spec[1]
		end
	end
end
require("lz.n").trigger_load(plugins)
vim.wait(100)
assert(not vim.g.mayon_load_error, vim.g.mayon_load_error)
vim.cmd.checkhealth()
vim.wait(1000)
local report = vim.api.nvim_buf_get_lines(0, 0, -1, false)
vim.fn.writefile(report, assert(vim.env.NVIM_HEALTH_REPORT))

local headless = #vim.api.nvim_list_uis() == 0
local errors, warnings = {}, {}
for _, line in ipairs(report) do
	if line:find("❌ ERROR", 1, true) then
		errors[#errors + 1] = line
	end
	if line:find("⚠️ WARNING", 1, true) then
		warnings[#warnings + 1] = line
	end
end

local accepted_errors = {}
local unaccepted_errors = {}
for _, line in ipairs(errors) do
	local accepted = false
	if headless then
		for _, entry in ipairs(sandbox_errors) do
			if line:find(entry.pattern, 1, true) then
				accepted = true
				break
			end
		end
	end
	if accepted then
		accepted_errors[#accepted_errors + 1] = line
	else
		unaccepted_errors[#unaccepted_errors + 1] = line
	end
end

local accepted_warning_lines = {}
local unknown_warnings = {}
for _, line in ipairs(warnings) do
	local accepted = false
	for _, pattern in ipairs(accepted_warnings) do
		if line:find(pattern) then
			accepted = true
			break
		end
	end
	if not accepted and headless then
		for _, pattern in ipairs(sandbox_warnings) do
			if line:find(pattern, 1, true) then
				accepted = true
				break
			end
		end
	end
	if accepted then
		accepted_warning_lines[#accepted_warning_lines + 1] = line
	else
		unknown_warnings[#unknown_warnings + 1] = line
	end
end

print(
	("checkhealth: %d ERROR (%d accepted sandbox, %d unaccepted), %d WARNING (%d accepted, %d unknown)"):format(
		#errors,
		#accepted_errors,
		#unaccepted_errors,
		#warnings,
		#accepted_warning_lines,
		#unknown_warnings
	)
)
for _, line in ipairs(unaccepted_errors) do
	io.stderr:write("unaccepted health ERROR: " .. line .. "\n")
end
for _, line in ipairs(unknown_warnings) do
	io.stderr:write("undocumented health WARNING: " .. line .. "\n")
end
if #unaccepted_errors > 0 then
	error("checkhealth reported unaccepted ERROR; inspect " .. vim.env.NVIM_HEALTH_REPORT)
end
if #unknown_warnings > 0 then
	error("checkhealth reported a WARNING outside the accepted list; update the whitelist and README together")
end
