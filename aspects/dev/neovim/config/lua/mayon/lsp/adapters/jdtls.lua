-- jdtls is the one server that needs a per-project workspace and the packaged
-- JVM debug/test bundles. The minimal package profile has no debug tools, so the
-- generated langsrv command from the language contribution is used unchanged and
-- nvim-jdtls integration stays disabled instead of failing at startup.
local M = {}

function M.finalize(config)
	local tools = require("mayon.generated.runtime").tools or {}
	if not tools.jdtls then
		return config
	end
	config.cmd = function(dispatchers, config_)
		local workspace = vim.fn.stdpath("cache") .. "/jdtls/" .. vim.fn.sha256(config_.root_dir or vim.fn.getcwd())
		vim.fn.mkdir(workspace, "p")
		return vim.lsp.rpc.start({ tools.jdtls, "-data", workspace }, dispatchers, { cwd = config_.root_dir })
	end
	config.root_markers = { { "pom.xml", "build.gradle", "settings.gradle", ".project", ".classpath" }, ".git" }
	return require("mayon.features.java_debug").configure(config)
end

return { finalize = M.finalize }
