local function notifications()
	return {
		["matlab/connection/update/server"] = function(_, result)
			local status = result and result.connectionStatus
			if status == "connecting" then
				vim.notify("MATLAB starting -- no completion yet", vim.log.levels.INFO, { title = "matlab_ls" })
			elseif status == "connected" then
				vim.notify("MATLAB ready", vim.log.levels.INFO, { title = "matlab_ls" })
			elseif status == "disconnected" then
				vim.notify("MATLAB disconnected", vim.log.levels.WARN, { title = "matlab_ls" })
			end
		end,
		["matlab/launchfailed"] = function()
			vim.notify(
				"MATLAB failed to launch -- check MATLAB_INSTALL_DIR",
				vim.log.levels.ERROR,
				{ title = "matlab_ls" }
			)
		end,
	}
end

return {
	config = {
		settings = {
			MATLAB = {
				installPath = vim.env.MATLAB_INSTALL_DIR or vim.fn.expand("~/.local/share/MATLAB/R2026a"),
				matlabConnectionTiming = "onStart",
				indexWorkspace = true,
				telemetry = false,
			},
		},
		handlers = notifications(),
	},
}
