-- Prefer the project virtualenv, then the active shell one. Passing the
-- interpreter explicitly keeps basedpyright's imports aligned with the runtime
-- the user actually executes.
local function python_path(_, config)
	local root = config.root_dir
	local python = root and (root .. "/.venv/bin/python")
	if not python or vim.fn.executable(python) ~= 1 then
		python = vim.env.VIRTUAL_ENV and (vim.env.VIRTUAL_ENV .. "/bin/python")
	end
	if python and vim.fn.executable(python) == 1 then
		config.settings = config.settings or {}
		config.settings.python = config.settings.python or {}
		config.settings.python.pythonPath = python
	end
end

return {
	config = {
		before_init = python_path,
		settings = {
			basedpyright = {
				analysis = {
					autoSearchPaths = true,
					autoImportCompletions = true,
					diagnosticMode = "openFilesOnly",
					typeCheckingMode = "standard",
					diagnosticSeverityOverrides = {
						reportUnusedImport = "none",
						reportUnusedVariable = "none",
						reportUnusedExpression = "none",
					},
				},
			},
		},
	},
}
