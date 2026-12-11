-- Native Neovim 0.13 multicursor. The repository removed multicursor.nvim, so
-- these public commands and the tracking extmarks in the "nvim.multicursor"
-- namespace are the runtime contract (:help mcursor, :help mcursor-api). Keys
-- are fed in normal mode rather than calling Lua internals, and every assertion
-- is based on extmarks/cursor/options so it stays headless-friendly.
local ns = vim.api.nvim_create_namespace("nvim.multicursor")

local function feed(keys)
	vim.api.nvim_feedkeys(vim.keycode(keys), "mtx", false)
end

local function marks()
	return vim.api.nvim_buf_get_extmarks(0, ns, 0, -1, {})
end

local function reset()
	vim.api.nvim_buf_clear_namespace(0, ns, 0, -1)
	vim.bo.follow = false
end

local dir = vim.fn.tempname()
vim.fn.mkdir(dir, "p")
local path = dir .. "/multicursor.txt"
vim.fn.writefile({ "alpha beta gamma", "delta epsilon", "zeta eta theta", "iota kappa" }, path)
vim.cmd.edit(path)
reset()
assert(#marks() == 0, "fixture buffer must start without multicursors")
assert(vim.bo.follow == false, "follow mode must default to off")

-- Q toggles a cursor at the current position and records it as an extmark.
vim.api.nvim_win_set_cursor(0, { 1, 0 })
feed("Q")
assert(#marks() == 1, "Q must add exactly one multicursor")
local mark = marks()[1]
assert(mark[2] == 0 and mark[3] == 0, "multicursor extmark must sit on the cursor row and column")
feed("Q")
assert(#marks() == 0, "Q on an existing multicursor must toggle it off")

-- [count]Q forces (un)placement instead of toggling: 1Q adds and 2Q removes
-- even when a cursor already exists at the primary position.
vim.api.nvim_win_set_cursor(0, { 2, 2 })
feed("1Q")
mark = assert(marks()[1], "1Q must force-add a multicursor")
assert(mark[2] == 1 and mark[3] == 2, "forced multicursor must use the cursor position")
feed("1Q")
assert(#marks() == 1, "1Q on an existing multicursor must not add a duplicate")
feed("2Q")
assert(#marks() == 0, "2Q must force-remove the multicursor at the primary position")
feed("2Q")
assert(#marks() == 0, "2Q on a position without a multicursor must be a no-op")

-- q= toggles buffer-local 'follow'; 2q= forces it off.
feed("q=")
assert(vim.bo.follow == true, "q= must enable multicursor follow mode")
feed("q=")
assert(vim.bo.follow == false, "q= must toggle follow mode off again")
feed("q=")
feed("2q=")
assert(vim.bo.follow == false, "2q= must force follow mode off")

-- zq{motion} places a cursor at every step of the motion. "zqj" walks one line
-- at a time from the current line to the end of the buffer.
reset()
vim.api.nvim_win_set_cursor(0, { 1, 0 })
feed("zqj")
local rows = {}
for _, entry in ipairs(marks()) do
	rows[#rows + 1] = entry[2]
end
table.sort(rows)
assert(vim.deep_equal(rows, { 0, 1, 2, 3 }), "zqj must place one cursor per line: " .. vim.inspect(rows))

-- {Visual}Q places a cursor on each selected line at the cursor column and
-- enables follow mode.
reset()
vim.api.nvim_win_set_cursor(0, { 1, 2 })
feed("v2jQ")
assert(vim.bo.follow == true, "v Q must enable follow mode")
rows = {}
for _, entry in ipairs(marks()) do
	rows[#rows + 1] = entry[2]
	assert(entry[3] == 2, "v Q must keep the cursor column")
end
table.sort(rows)
assert(vim.deep_equal(rows, { 0, 1, 2 }), "v Q must place a cursor per selected line: " .. vim.inspect(rows))

-- ]C/[C jump between placed cursors (the primary cursor is not a multicursor).
reset()
vim.api.nvim_win_set_cursor(0, { 1, 0 })
feed("1Q")
vim.api.nvim_win_set_cursor(0, { 4, 0 })
feed("1Q")
assert(#marks() == 2, "two 1Q placements must create two multicursors")
vim.api.nvim_win_set_cursor(0, { 1, 0 })
feed("]C")
assert(vim.deep_equal(vim.api.nvim_win_get_cursor(0), { 4, 0 }), "]C must jump to the next cursor")
feed("[C")
assert(vim.deep_equal(vim.api.nvim_win_get_cursor(0), { 1, 0 }), "[C must jump back to the previous cursor")

reset()
vim.cmd("bwipeout!")
vim.fn.delete(dir, "rf")
assert(not vim.g.mayon_load_error, vim.g.mayon_load_error)
assert(vim.v.errmsg == "", vim.v.errmsg)
print("native multicursor commands passed")
