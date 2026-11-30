-- First-save contract: the very first write of a fresh buffer must go through
-- conform (format_on_save) and nvim-lint, even when the plugins only became
-- needed at write time. This is the regression test for moving their setup
-- later than BufReadPre (plan P2, tests/save_hooks.lua).
local dir = vim.fn.tempname()
vim.fn.mkdir(dir, "p")
local path = dir .. "/fixture.sh"
local unformatted = {
	"if [ 1 ];then echo x;fi",
	"unused_but_set=1",
}
vim.fn.writefile(unformatted, path)
vim.cmd.edit(vim.fn.fnameescape(path))
assert(vim.bo.filetype == "sh", "save fixture must resolve to a shell buffer: " .. tostring(vim.bo.filetype))

vim.cmd.write()
assert(not vim.bo.modified, "the first save must complete")

local formatted = vim.fn.readfile(path)
assert(
	formatted[1] ~= unformatted[1] and formatted[1]:find("^if %[ 1 %]; then"),
	vim.inspect({ lines = formatted, expected = "shfmt format_on_save output" })
)

local linted = vim.wait(15000, function()
	for _, diagnostic in ipairs(vim.diagnostic.get(0)) do
		if diagnostic.source == "shellcheck" or tostring(diagnostic.message):find("SC%d") then
			return true
		end
	end
	return false
end, 50)
assert(linted, "the first save must run nvim-lint: " .. vim.inspect(vim.diagnostic.get(0)))

vim.fn.delete(dir, "rf")
print("first save formats through conform and lints through nvim-lint")
