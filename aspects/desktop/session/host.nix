{
  config,
  pkgs,
  ...
}:
{
  # GSR ships `gpu-screen-recorder` plus the setcap `gsr-kms-server` wrapper;
  # the module installs both and the wrapper is what makes promptless KMS
  # capture work from a normal user session.
  programs.gpu-screen-recorder.enable = true;

  # Rikka-style instant replay: keep the last 60 s in RAM and save on demand
  # through `gsr-cli save-replay`. The unit is session-scoped, so it starts
  # and stops with the Umbriel graphical session.
  systemd.user.services.gsr-replay = {
    description = "GPU Screen Recorder instant replay buffer";
    partOf = [ "graphical-session.target" ];
    after = [ "graphical-session.target" ];
    wantedBy = [ "graphical-session.target" ];
    serviceConfig = {
      ExecStartPre = "${pkgs.coreutils}/bin/mkdir -p %h/Videos/Replays";
      ExecStart = "${config.programs.gpu-screen-recorder.package}/bin/gpu-screen-recorder -w screen -f 60 -c mp4 -q 40000 -bm cbr -a default_output -r 60 -replay-storage ram -o %h/Videos/Replays -ipc %t/gsr-replay.sock -v no";
      Restart = "on-failure";
      RestartSec = 5;
    };
  };

  # Every nixpkgs Wayland session module (including `programs.umbriel`)
  # enables services.graphical-desktop, and graphical-desktop.nix turns
  # speechd on with `lib.mkDefault`. That drags in speech-dispatcher and,
  # behind it, mbrola-voices -- 630 MB of text-to-speech voice data for a
  # screen reader nothing here uses. A plain assignment outranks that default.
  # The only thing that stops working is "read aloud" in browsers; flip this
  # back if that is ever wanted.
  services.speechd.enable = false;
}
