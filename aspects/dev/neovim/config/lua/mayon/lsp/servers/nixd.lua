-- nixd needs the pinned nixpkgs source and, inside this repository, the host
-- flake options. Both are build-time data; nothing is resolved at runtime.
local runtime = require("mayon.generated.runtime")
local nix_options = runtime.nix_options or {}
local nixpkgs_expr = "import " .. runtime.nixpkgs_path .. " { }"

local function nixd_options_for_repository(config, options)
	options = options or nix_options
	local root = options.flake
	local host = options.host
	if not root or root == "" then
		return
	end
	local project = config.root_dir
	if not project then
		return
	end
	root = vim.uv.fs_realpath(root) or vim.fs.normalize(vim.fn.expand(root))
	project = vim.uv.fs_realpath(project) or vim.fs.normalize(project)
	if project ~= root and project:sub(1, #root + 1) ~= root .. "/" then
		return
	end
	local flake = string.format("(builtins.getFlake %q)", root)
	config.settings = config.settings or {}
	config.settings.nixd = config.settings.nixd or {}
	if host and host ~= "" then
		config.settings.nixd.nixpkgs = { expr = flake .. ".nixosConfigurations." .. host .. ".pkgs" }
		config.settings.nixd.options = {
			nixos = { expr = flake .. ".nixosConfigurations." .. host .. ".options" },
			home_manager = {
				expr = flake .. ".nixosConfigurations." .. host .. ".options.home-manager.users.type.getSubOptions []",
			},
		}
	else
		config.settings.nixd.nixpkgs = { expr = "import (" .. flake .. ").inputs.nixpkgs { }" }
	end
end

local M = {
	config = {
		before_init = function(_, config)
			nixd_options_for_repository(config)
		end,
		settings = {
			nixd = {
				nixpkgs = { expr = nixpkgs_expr },
				formatting = { command = { "nixfmt" } },
			},
		},
	},
}

function M.finalize(config)
	-- nixd starts its default workers before workspace/configuration returns.
	-- Seed them without channels/NIX_PATH; before_init still selects this
	-- repository's host options when the document belongs to that workspace.
	vim.list_extend(config.cmd, { "--nixpkgs-expr=" .. nixpkgs_expr, "--nixos-options-expr={}" })
end

M.options_for_repository = nixd_options_for_repository

return M
