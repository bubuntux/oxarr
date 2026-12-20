self:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.services.oxarr;
in
{
  options.services.oxarr = {
    enable = lib.mkEnableOption "oxarr media cataloging and streaming daemon";

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.oxarr;
      defaultText = lib.literalExpression "inputs.oxarr.packages.\${pkgs.stdenv.hostPlatform.system}.oxarr";
      description = "The oxarr package to run.";
    };

    host = lib.mkOption {
      type = lib.types.str;
      default = "127.0.0.1";
      description = "IP address the oxarr HTTP server binds to.";
    };

    port = lib.mkOption {
      type = lib.types.port;
      default = 8080;
      description = "TCP port the oxarr HTTP server listens on.";
    };

    dataDir = lib.mkOption {
      type = lib.types.str;
      default = "/var/lib/oxarr";
      description = "Directory where oxarr stores its SQLite database and state.";
    };

    user = lib.mkOption {
      type = lib.types.str;
      default = "oxarr";
      description = "User account under which oxarr runs.";
    };

    group = lib.mkOption {
      type = lib.types.str;
      default = "oxarr";
      description = "Group under which oxarr runs (set to e.g. 'media' to share NAS library access).";
    };

    logLevel = lib.mkOption {
      type = lib.types.str;
      default = "oxarr=info,tower_http=info,warn";
      description = "RUST_LOG filter directive for oxarr.";
    };

    environmentFiles = lib.mkOption {
      type = lib.types.listOf lib.types.path;
      default = [ ];
      example = [ "/run/secrets/oxarr.env" ];
      description = "Optional list of systemd EnvironmentFile paths for secrets such as TMDB_API_KEY.";
    };

    openFirewall = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = "Whether to open the configured TCP port in the firewall.";
    };
  };

  config = lib.mkIf cfg.enable {
    users.users = lib.mkIf (cfg.user == "oxarr") {
      oxarr = {
        isSystemUser = true;
        group = cfg.group;
        home = cfg.dataDir;
        description = "oxarr service user";
      };
    };

    users.groups = lib.mkIf (cfg.group == "oxarr") {
      oxarr = { };
    };

    networking.firewall.allowedTCPPorts = lib.mkIf cfg.openFirewall [ cfg.port ];

    systemd.tmpfiles.rules = lib.mkIf (cfg.dataDir != "/var/lib/oxarr") [
      "d '${cfg.dataDir}' 0750 ${cfg.user} ${cfg.group} - -"
    ];

    systemd.services.oxarr = {
      description = "oxarr media cataloging and streaming daemon";
      after = [ "network-online.target" ];
      wants = [ "network-online.target" ];
      wantedBy = [ "multi-user.target" ];

      environment = {
        OXARR_HOST = cfg.host;
        OXARR_PORT = toString cfg.port;
        OXARR_DATA_DIR = cfg.dataDir;
        RUST_LOG = cfg.logLevel;
      };

      serviceConfig = {
        Type = "simple";
        User = cfg.user;
        Group = cfg.group;
        ExecStart = lib.getExe cfg.package;
        StateDirectory = lib.mkIf (cfg.dataDir == "/var/lib/oxarr") "oxarr";
        StateDirectoryMode = "0750";
        EnvironmentFile = cfg.environmentFiles;
        Restart = "on-failure";
        RestartSec = 5;

        # Hardening (keeps OS read-only while allowing reads from mounted media dirs)
        CapabilityBoundingSet = "";
        NoNewPrivileges = true;
        PrivateTmp = true;
        ProtectSystem = "strict";
        ReadWritePaths = [ cfg.dataDir ];
        ProtectClock = true;
        ProtectHostname = true;
        ProtectKernelLogs = true;
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        ProtectControlGroups = true;
        RestrictAddressFamilies = [
          "AF_INET"
          "AF_INET6"
          "AF_UNIX"
        ];
        RestrictNamespaces = true;
        RestrictRealtime = true;
        RestrictSUIDSGID = true;
        LockPersonality = true;
        SystemCallArchitectures = "native";
      };
    };
  };
}
