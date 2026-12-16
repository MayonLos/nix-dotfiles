# SakuraFrp client

Installs the SakuraFrp fork of `frpc` (`0.51.0-sakura-15.1`) and a small launcher, so this machine can publish a loopback service through a [SakuraFrp](https://www.natfrp.com/) tunnel. It is the client side only: the vendor account, tunnel definitions and node choice stay on the website.

SakuraFrp runs a modified frp with its own token login and node protocol. Its clients must carry the `sakura` version suffix; the nixpkgs `frp` package and other upstream builds cannot sign in to their nodes. The vendor publishes binaries only, so `package.nix` pins the download URL and SHA-256; there is no source build and no runtime fetch.

## Inputs and outputs

Inputs: none. The feature installs packages for the bound account and declares no secret, service, socket or firewall rule.

Outputs:

| Path | Purpose |
|---|---|
| `frpc` | The pinned vendor binary. |
| `sakura-frpc` | Launcher that reads the access token without echo and joins tunnel IDs. |

No tunnel starts by itself. The access token is read from `NATFRP_TOKEN` or prompted for; tunnel IDs are positional arguments. Both are passed to `frpc` through the environment, so the token never appears in argv, the shell history or the Nix store; same-UID processes can still read it through `/proc/<pid>/environ` and `ps eww`. `frpc` also accepts `-f <token>:<id>` directly, but that form exposes the token in both argv and environment.

## Usage

1. Create a tunnel on the SakuraFrp panel. For the DeepSeek Harness Web UI the local endpoint is `127.0.0.1:3080` on protocol TCP; the panel then shows the public endpoint as `<node-domain>:<remote-port>`.
2. Copy the access token from `https://www.natfrp.com/user/` (not the account password).
3. Start the tunnel:

```sh
sakura-frpc <tunnel-id> [<tunnel-id> ...]
```

The process keeps running in the foreground; `Ctrl-C` stops the tunnel and closes the public port. No systemd unit is declared, so restarting it after suspend or reboot is manual.

## Publishing the Web UI

The Web UI listens on loopback and keeps doing so; the tunnel client dials out, so no firewall port and no `--host` change is needed. The Host/Origin fence still compares the browser authority, so the public endpoint must be trusted explicitly:

```sh
dsh web --no-open \
  --public-url http://<node-domain>:<remote-port>/ \
  --trusted-host <node-domain>:<remote-port>
```

`--trusted-host` admits the authority; without it every `/api` call and WebSocket stream is rejected with 403. `--public-url` only controls the printed, opened and advertised URL. The launch token in that URL is a process credential, so share the URL only with the intended user.

A plain TCP tunnel carries the launch token and the session cookie unencrypted. Enable SakuraFrp access authentication (`auth_pass`) on the tunnel, and terminate TLS there (`auto_https` with a certificate for the domain) or in front of it, when the endpoint is reachable from the internet. The session cookie is only marked `Secure` when the listener itself serves HTTPS.

## Owned files and removal

The feature owns nothing outside the Nix store and the Home Manager profile. Owned repository files are `default.nix`, `home.nix`, `package.nix`, `checks.nix`, and this README; all other files under the feature directory are private. Removing it withdraws both commands; it does not delete the SakuraFrp account, the tunnel definitions, the access token or any downloaded client copy outside the profile.

If the vendor releases a newer `0.51.0-sakura-15+` build, bump `version` in `package.nix` and replace `hash` with the SHA-256 SRI of the new `frpc_linux_amd64_noupx` download (`nix hash file --type sha256 --sri <file>`); the vendor rejects older clients.
