assert(vim.g.mayon_config_loaded and vim.g.colors_name == "onedark")
assert(vim.env.NVIM_NOTTYFAST == "1" and not vim.o.ttyfast, "wrapper must skip the blocking early terminal probe")
assert(vim.o.background == "dark" and vim.o.termguicolors, "editor must explicitly configure dark/truecolor")
local mode = assert(vim.env.NVIM_CHECK_MODE)
if mode ~= "dev" then
	assert(package.loaded["mayon.generated_highlights"], "packaged editor must use its compiled theme")
else
	assert(not package.loaded["mayon.generated_highlights"], "development override must use the live theme adapter")
end
if mode == "reduced" then
	assert(require("mayon.generated.theme").palette.reducedMotion)
	assert(not require("snacks").config.scroll.enabled)
	assert(not require("snacks").config.dim.animate.enabled)
	vim.api.nvim_exec_autocmds("User", { pattern = "MayonVeryLazy" })
elseif mode == "dev" then
	assert(vim.env.NVIM_CONFIG_DIR == vim.env.NVIM_EXPECTED_CONFIG_DIR)
	assert(require("mayon.generated.languages").servers.clangd)
elseif mode == "normal" then
	assert(vim.env.NVIM_CONFIG_DIR ~= "/invalid-config")
elseif mode == "minimal" then
	-- The minimal package profile drops the debug tool closure but keeps the
	-- same config and plugin inventory; the debug feature explains the gap.
	local tools = require("mayon.generated.runtime").tools or {}
	assert(
		tools.gdb == nil and tools.codelldb == nil and tools.jdtls == nil and tools.probe_rs == nil,
		"minimal profile must not inject debug tools"
	)
	assert(tools.copilot ~= nil and tools.sqlite3 ~= nil, "minimal profile keeps non-debug tools")
	assert(require("mayon.generated.languages").servers.jdtls, "minimal profile must keep the Java language server")
	assert(require("mayon.features.debug").available() == false, "minimal profile must report debug tools as absent")
else
	error("Unknown wrapper check mode: " .. mode)
end
print("Wrapper mode passed: " .. mode)
