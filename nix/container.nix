{
  lib,
  pkgs,
  nix2container,
  oxarr,
}:
let
  rootFs = pkgs.runCommand "oxarr-rootfs" { } ''
    mkdir -p "$out/etc" "$out/data" "$out/media" "$out/tmp"
    cat > "$out/etc/passwd" << 'EOF'
root:x:0:0:root:/root:/bin/sh
oxarr:x:1000:1000:oxarr:/data:/sbin/nologin
EOF
    cat > "$out/etc/group" << 'EOF'
root:x:0:
oxarr:x:1000:
EOF
  '';

  rootEnv = pkgs.buildEnv {
    name = "oxarr-image-root";
    paths = [
      rootFs
      pkgs.cacert
      pkgs.tzdata
    ];
    pathsToLink = [
      "/data"
      "/media"
      "/tmp"
      "/etc"
      "/share/zoneinfo"
    ];
  };

  baseLayer = nix2container.buildLayer {
    deps = [
      pkgs.glibc
      pkgs.sqlite.out
      pkgs.cacert
      pkgs.tzdata
    ];
  };

  ffmpegLayer = nix2container.buildLayer {
    deps = [ pkgs.ffmpeg-headless ];
    layers = [ baseLayer ];
  };
in
nix2container.buildImage {
  name = "ghcr.io/bubuntux/oxarr";
  tag = oxarr.version;

  copyToRoot = [ rootEnv ];

  perms = [
    {
      path = rootEnv;
      regex = "/data";
      mode = "0755";
      uid = 1000;
      gid = 1000;
    }
    {
      path = rootEnv;
      regex = "/tmp";
      mode = "1777";
      uid = 0;
      gid = 0;
    }
  ];

  layers = [
    baseLayer
    ffmpegLayer
  ];

  config = {
    Entrypoint = [ (lib.getExe oxarr) ];
    User = "1000:1000";
    WorkingDir = "/data";
    Env = [
      "OXARR_DATA_DIR=/data"
      "OXARR_HOST=0.0.0.0"
      "OXARR_PORT=8080"
      "RUST_LOG=oxarr=info,tower_http=info,warn"
      "SSL_CERT_FILE=${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt"
      "TZDIR=${pkgs.tzdata}/share/zoneinfo"
    ];
    ExposedPorts = {
      "8080/tcp" = { };
    };
    Volumes = {
      "/data" = { };
      "/media" = { };
    };
    Labels = {
      "org.opencontainers.image.source" = "https://github.com/bubuntux/oxarr";
      "org.opencontainers.image.description" = "Unified media cataloging, inspection, and streaming daemon";
      "org.opencontainers.image.licenses" = "GPL-3.0-or-later";
      "org.opencontainers.image.version" = oxarr.version;
    };
  };
}
