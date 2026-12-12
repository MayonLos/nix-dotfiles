-- jdtls is the one server that needs a per-project workspace; the generated
-- language contract only names the bare PATH command.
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
	return config
end

return { finalize = M.finalize }
