-- :luafile does not split trailing | commands. Keep failure handling in Lua
-- so startup/test errors cannot be hidden by a later successful :qa!.
local ok, err = xpcall(function()
	assert(vim.v.errmsg == "", "startup error: " .. vim.v.errmsg)
	local test = assert(vim.env.NVIM_TEST_FILE, "NVIM_TEST_FILE is required")
	-- These tests need the same lazy entries a first document would trigger.
	-- Native completion installs on InsertEnter and the LSP graph starts from
	-- the first filetype with a configured server (see plugins/completion.lua
	-- and plugins/languages.lua); trigger both entry points the production
	-- editor uses instead of reaching into the modules under test.
	if
		test:match("/completion.lua$")
		or test:match("/completion_ui.lua$")
		or test:match("/lua_workspace.lua$")
		or test:match("/integration.lua$")
		or test:match("/native.lua$")
	then
		vim.api.nvim_exec_autocmds("InsertEnter", {})
		vim.bo.filetype = "text"
		-- These tests exercise the production LSP graph without opening a
		-- document whose filetype has a configured server, so load the same
		-- lazy entry the startup gate would use.
		require("lz.n").trigger_load("nvim-lspconfig")
		if test:match("/lua_workspace.lua$") then
			require("lz.n").trigger_load("lazydev.nvim")
		end
	end
	dofile(test)
	vim.wait(50, function()
		return vim.g.mayon_load_error ~= nil
	end, 10)
	assert(not vim.g.mayon_load_error, vim.g.mayon_load_error)
	-- Nvim 0.13's vim.lsp.health clears a scratch syntax group with `silent!`;
	-- the suppressed E28 remains in v:errmsg when a test runs :checkhealth.
	-- Drop only that known message; any other delayed error still fails.
	if vim.v.errmsg:match("No such highlight group name: healthLspCurBuf") then
		vim.v.errmsg = ""
	end
	assert(vim.v.errmsg == "", "delayed runtime error: " .. vim.v.errmsg)
	if _G.MayonSelfcheck then
		vim.wait(250)
		local errors = MayonSelfcheck.finish()
		assert(#errors == 0, "captured runtime ERROR: " .. vim.inspect(errors))
	end
end, debug.traceback)
if not ok then
	io.stderr:write(tostring(err) .. "\n")
	vim.cmd("cquit 1")
end
vim.cmd("qa!")
