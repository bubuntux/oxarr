{
  lib,
  rustPlatform,
  makeWrapper,
  pkg-config,
  sqlite,
  ffmpeg-headless,
}:
let
  cargoToml = builtins.fromTOML (builtins.readFile ../Cargo.toml);
  fs = lib.fileset;
in
rustPlatform.buildRustPackage {
  pname = "oxarr";
  version = cargoToml.workspace.package.version;

  src = fs.toSource {
    root = ../.;
    fileset = fs.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../oxarr
      ../assets
    ];
  };

  cargoLock.lockFile = ../Cargo.lock;

  cargoBuildFlags = [
    "-p"
    "oxarr-server"
  ];

  nativeBuildInputs = [
    makeWrapper
    pkg-config
  ];

  buildInputs = [ sqlite ];

  nativeCheckInputs = [ ffmpeg-headless ];

  postInstall = ''
    wrapProgram "$out/bin/oxarr-server" \
      --prefix PATH : ${lib.makeBinPath [ ffmpeg-headless ]}
  '';

  meta = {
    description = "Unified media cataloging, inspection, and streaming daemon";
    homepage = "https://github.com/bubuntux/oxarr";
    license = lib.licenses.gpl3Plus;
    mainProgram = "oxarr-server";
    platforms = lib.platforms.unix;
  };
}
