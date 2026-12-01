{
  lib,
  pkgs,
  nixos,
  home,
  root,
  ...
}:
let
  inherit (nixos) sops;
  users = nixos.users.users;
  zshInit = home.programs.zsh.initContent or "";
  templateNames = builtins.attrNames sops.templates;
  templateEntries = lib.mapAttrsToList (name: template: template // { inherit name; }) sops.templates;
  secretNames = builtins.attrNames sops.secrets;

  # A template placeholder is a value that sops-install-secrets substitutes at
  # activation time. Only the encrypted sops file and these placeholders may
  # reach the Nix store; the decrypted value must never be rendered at build.
  placeholders = sops.placeholder;
  knownPlaceholders = lib.mapAttrs' (
    name: value: lib.nameValuePair (toString value) name
  ) placeholders;
  templatePlaceholders =
    text:
    map builtins.head (
      builtins.filter builtins.isList (builtins.split "(<SOPS:[0-9a-f]+:PLACEHOLDER>)" (toString text))
    );

  # Consumers reference a secret either through the shell export pairs
  # (`name:VARIABLE` in the generated zsh init) or through a template
  # placeholder. Anything declared but not referenced is dead secret material.
  referencedSecrets = builtins.filter (
    name:
    lib.hasInfix "${name}:" zshInit
    || builtins.any (
      text:
      let
        placeholder = placeholders.${name} or null;
      in
      placeholder != null && lib.hasInfix (toString placeholder) text
    ) (map (template: template.content or "") templateEntries)
  ) secretNames;

  validOwner =
    userSet: owner:
    owner != null && builtins.isString owner && userSet ? ${owner} && userSet.${owner}.isNormalUser;

  # Shape a single policy message; a plain lib.optional call keeps statix from
  # flagging parentheses around the primitive message expression.
  optionalError = condition: message: lib.optional condition message;

  # Pure policy functions. They are also the negative-fixture entry points, so
  # they must not read the evaluated configuration themselves.
  secretErrors =
    {
      secrets,
      users,
      defaultSopsFile,
    }:
    let
      entries = lib.mapAttrsToList (name: secret: secret // { inherit name; }) secrets;
    in
    lib.concatMap (
      entry:
      optionalError (
        entry.path != "/run/secrets/${entry.name}"
      ) "secret ${entry.name} must resolve to /run/secrets/${entry.name}, not ${entry.path}"
      ++ optionalError (lib.hasPrefix "/nix/store" entry.path) "secret ${entry.name} is stored in the Nix store"
      ++ optionalError (entry.mode != "0400") "secret ${entry.name} mode must be 0400, not ${entry.mode}"
      ++ optionalError (
        !(validOwner users entry.owner)
      ) "secret ${entry.name} owner must be a declared normal user"
      ++ optionalError (
        entry.group != "root"
      ) "secret ${entry.name} group must be root, not ${entry.group}"
      ++ optionalError entry.neededForUsers "secret ${entry.name} must not be decrypted before users exist"
      ++ optionalError (
        entry.key != entry.name
      ) "secret ${entry.name} must use its own name as the sops key"
      ++ optionalError (
        toString entry.sopsFile != toString defaultSopsFile
      ) "secret ${entry.name} must use the host default sops file"
    ) entries
    ++ optionalError (
      builtins.length (lib.unique (map (entry: entry.path) entries)) != builtins.length entries
    ) "two sops secrets resolve to the same runtime path";

  templateErrors =
    {
      templates,
      extraOptions,
      users,
    }:
    lib.concatMap (
      entry:
      optionalError (
        entry.path != "/run/secrets/rendered/${entry.name}"
      ) "template ${entry.name} must resolve to /run/secrets/rendered/${entry.name}, not ${entry.path}"
      ++ optionalError (lib.hasPrefix "/nix/store" entry.path) "template ${entry.name} is stored in the Nix store"
      ++ optionalError (
        entry.mode != "0400"
      ) "template ${entry.name} mode must be 0400, not ${entry.mode}"
      ++ optionalError (
        !(validOwner users entry.owner)
      ) "template ${entry.name} owner must be a declared normal user"
      ++ optionalError (
        entry.group != "root"
      ) "template ${entry.name} group must be root, not ${entry.group}"
      ++ optionalError (
        !(builtins.isString entry.content) || entry.content == ""
      ) "template ${entry.name} must render content"
      ++ optionalError (lib.hasInfix "ENC[" entry.content) "template ${entry.name} embeds ciphertext instead of a runtime placeholder"
      ++ optionalError (lib.hasInfix "/run/secrets/" entry.content) "template ${entry.name} embeds a runtime secret path instead of a placeholder"
      ++ optionalError (
        templatePlaceholders entry.content == [ ]
      ) "template ${entry.name} has no sops placeholder"
      ++ optionalError (
        lib.hasInfix entry.path extraOptions && !(lib.elem "nix-daemon.service" entry.restartUnits)
      ) "template ${entry.name} feeds /etc/nix/nix.conf without restarting nix-daemon.service"
    ) (lib.mapAttrsToList (name: template: template // { inherit name; }) templates);

  placeholderErrors =
    { templates, known }:
    let
      found = lib.unique (
        lib.concatMap (entry: templatePlaceholders (entry.content or "")) (builtins.attrValues templates)
      );
    in
    map (placeholder: "template references unknown sops placeholder ${placeholder}") (
      builtins.filter (placeholder: !(builtins.hasAttr placeholder known)) found
    );

  consumerErrors =
    { declared, referenced }:
    map (name: "secret ${name} is declared but no consumer references it") (
      builtins.filter (name: !(lib.elem name referenced)) declared
    )
    ++ map (name: "consumer references undeclared secret ${name}") (
      builtins.filter (name: !(lib.elem name declared)) referenced
    );

  sopsFileErrors =
    {
      declaredKeys,
      text,
    }:
    let
      mappingLines = map (line: builtins.match "([A-Za-z0-9_.-]+): (.*)" line) (
        lib.splitString "\n" text
      );
      plaintextKeys = builtins.filter (
        match:
        match != null && builtins.head match != "sops" && !(lib.hasPrefix "ENC[" (builtins.elemAt match 1))
      ) mappingLines;
    in
    optionalError (!(lib.hasInfix "sops:" text)) "sops file has no sops metadata"
    ++ optionalError (!(lib.hasInfix "mac: ENC[" text)) "sops file has no encrypted MAC"
    ++ optionalError (!(lib.hasInfix "recipient: age1" text)) "sops file has no age recipient"
    ++ lib.optional (plaintextKeys != [ ]) (
      "sops file has plaintext values for keys: "
      + lib.concatMapStringsSep ", " (match: builtins.head match) plaintextKeys
    )
    ++ map (key: "declared sops key ${key} is missing or not encrypted") (
      builtins.filter (key: !(lib.hasInfix "${key}: ENC[" text)) declaredKeys
    );

  # Negative fixtures prove each audit rejects deliberately broken input before
  # the same functions run against the real configuration.
  fixtureUsers = {
    mayon.isNormalUser = true;
    ghost.isNormalUser = false;
  };
  fixtureSecret = {
    name = "demo";
    path = "/run/secrets/demo";
    mode = "0400";
    owner = "mayon";
    group = "root";
    neededForUsers = false;
    key = "demo";
    sopsFile = "/fixture/secrets.yaml";
  };
  fixtureGoodSecret = fixtureSecret;
  fixtureBadSecret = fixtureSecret // {
    path = "/nix/store/00000000000000000000000000000000-secret";
    mode = "0644";
    owner = "ghost";
    group = "users";
    neededForUsers = true;
  };
  fixtureGoodTemplate = {
    path = "/run/secrets/rendered/demo.conf";
    mode = "0400";
    owner = "mayon";
    group = "root";
    content = "token = <SOPS:0123456789abcdef:PLACEHOLDER>\n";
    restartUnits = [ "nix-daemon.service" ];
  };
  fixtureBadTemplate = {
    path = "/nix/store/00000000000000000000000000000000-template";
    mode = "0644";
    owner = "ghost";
    group = "users";
    content = "token = demo\n";
    restartUnits = [ ];
  };
  fixtureBadPlaceholderTemplate = fixtureGoodTemplate // {
    content = "token = <SOPS:deadbeefdeadbeef:PLACEHOLDER>\n";
  };
  fixtureExtraOptions = "!include /run/secrets/rendered/demo.conf\n";
  fixtureGoodSops = ''
    demo: ENC[AES256_GCM,data:Zml4dHVyZQ==]
    sops:
        age:
            - recipient: age1fixtureplaceholder0000000000000000000000000000000000000
        mac: ENC[AES256_GCM,data:Zml4dHVyZQ==]
  '';
  fixtureBadSops = "demo: plaintext\n";
  fixtureChecked =
    secretErrors {
      secrets = {
        demo = fixtureGoodSecret;
      };
      users = fixtureUsers;
      defaultSopsFile = "/fixture/secrets.yaml";
    } == [ ]
    &&
      secretErrors {
        secrets = {
          demo = fixtureBadSecret;
        };
        users = fixtureUsers;
        defaultSopsFile = "/fixture/secrets.yaml";
      } != [ ]
    &&
      templateErrors {
        templates = {
          "demo.conf" = fixtureGoodTemplate;
        };
        extraOptions = fixtureExtraOptions;
        users = fixtureUsers;
      } == [ ]
    &&
      templateErrors {
        templates = {
          "demo.conf" = fixtureBadTemplate;
        };
        extraOptions = fixtureExtraOptions;
        users = fixtureUsers;
      } != [ ]
    &&
      placeholderErrors {
        templates = {
          "demo.conf" = fixtureGoodTemplate;
        };
        known = {
          "<SOPS:0123456789abcdef:PLACEHOLDER>" = "demo";
        };
      } == [ ]
    &&
      placeholderErrors {
        templates = {
          "demo.conf" = fixtureBadPlaceholderTemplate;
        };
        known = {
          "<SOPS:0123456789abcdef:PLACEHOLDER>" = "demo";
        };
      } != [ ]
    &&
      consumerErrors {
        declared = [ "demo" ];
        referenced = [ "demo" ];
      } == [ ]
    &&
      consumerErrors {
        declared = [
          "demo"
          "dead"
        ];
        referenced = [ "demo" ];
      } != [ ]
    &&
      sopsFileErrors {
        declaredKeys = [ "demo" ];
        text = fixtureGoodSops;
      } == [ ]
    &&
      sopsFileErrors {
        declaredKeys = [ "demo" ];
        text = fixtureBadSops;
      } != [ ];

  sopsText = builtins.readFile sops.defaultSopsFile;
  sopsHash = builtins.hashFile "sha256" sops.defaultSopsFile;
  trackedSecrets = builtins.readDir ../../secrets;
  matchingTrackedFiles = lib.filter (
    name: builtins.hashFile "sha256" (../../secrets + "/${name}") == sopsHash
  ) (builtins.attrNames (lib.filterAttrs (_: kind: kind == "regular") trackedSecrets));
  sessionVariables = builtins.toJSON home.home.sessionVariables;

  realErrors =
    secretErrors {
      inherit (sops) secrets defaultSopsFile;
      inherit users;
    }
    ++ templateErrors {
      inherit (sops) templates;
      inherit (nixos.nix) extraOptions;
      inherit users;
    }
    ++ placeholderErrors {
      inherit (sops) templates;
      known = knownPlaceholders;
    }
    ++ consumerErrors {
      declared = secretNames;
      referenced = referencedSecrets;
    }
    ++ sopsFileErrors {
      declaredKeys = map (name: sops.secrets.${name}.key) secretNames;
      text = sopsText;
    }
    ++ optionalError (
      builtins.length matchingTrackedFiles != 1
    ) "configured sops file is not exactly one tracked file in secrets/"
    ++ optionalError (!sops.validateSopsFiles) "sops.validateSopsFiles must stay enabled"
    ++ optionalError (
      nixos.nix.settings ? access-tokens
    ) "access-tokens must stay in the runtime sops template, not nix.settings"
    ++ optionalError (lib.hasInfix "access-tokens =" nixos.nix.extraOptions) "nix.extraOptions must only include the runtime template"
    ++ optionalError (lib.hasInfix "/run/secrets" sessionVariables) "session variables must not point at decrypted secret files"
    ++ optionalError (lib.hasInfix "/run/secrets" (builtins.toJSON nixos.environment.variables)) "system environment variables must not point at decrypted secret files"
    ++ optionalError (lib.hasInfix "ENC[" zshInit) "generated zsh init must not embed sops ciphertext";

  # The scanner re-checks the same policy against the tracked repository from a
  # derivation, so the plaintext scan and its negative fixture also run when
  # the check is built, not only during evaluation.
  expected = pkgs.writeText "secrets-hygiene-expected.json" (
    builtins.toJSON {
      sopsFileBasename = builtins.baseNameOf (toString sops.defaultSopsFile);
      secrets = map (name: {
        inherit name;
        inherit (sops.secrets.${name}) key mode owner;
        inherit (sops.secrets.${name}) path;
      }) secretNames;
      templates = map (name: {
        inherit name;
        inherit (sops.templates.${name}) path mode;
      }) templateNames;
    }
  );
in
assert lib.assertMsg fixtureChecked
  "secrets-hygiene self-test: negative fixtures were not detected";
assert lib.assertMsg (
  realErrors == [ ]
) "secrets-hygiene failures:\n${lib.concatStringsSep "\n" realErrors}";
pkgs.runCommand "secrets-hygiene-check" { nativeBuildInputs = [ pkgs.python3 ]; } ''
  python3 ${./secrets-hygiene.py} --self-test
  python3 ${./secrets-hygiene.py} ${root} ${expected} > "$out"
''
