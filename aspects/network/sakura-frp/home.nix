{ pkgs, ... }:
let
  frpc = import ./package.nix { inherit pkgs; };

  # The vendor CLI accepts the access token only through -f or NATFRP_TOKEN.
  # The wrapper prompts for it without echo and passes both token and tunnel
  # IDs through the environment, so neither ends up in the process argv, the
  # shell history, or the Nix store. Multiple IDs are joined with commas.
  launch = pkgs.writeShellApplication {
    name = "sakura-frpc";
    runtimeInputs = [ frpc ];
    text = ''
      if (( $# == 0 )); then
        echo '用法：sakura-frpc <隧道 ID> [隧道 ID ...]' >&2
        echo '已设置 NATFRP_TOKEN 时直接使用，否则无回显提示输入访问密钥。' >&2
        exit 2
      fi

      if [[ -z ''${NATFRP_TOKEN:-} ]]; then
        read -rsp 'SakuraFrp 访问密钥（输入不回显）：' NATFRP_TOKEN || {
          echo '读取访问密钥失败' >&2
          exit 1
        }
        echo
      fi
      if [[ -z $NATFRP_TOKEN ]]; then
        echo '访问密钥为空' >&2
        exit 1
      fi
      export NATFRP_TOKEN

      NATFRP_TARGET="''${*// /,}"
      export NATFRP_TARGET

      exec frpc --disable_log_color --no_check_update
    '';
  };
in
{
  home.packages = [
    frpc
    launch
  ];
}
