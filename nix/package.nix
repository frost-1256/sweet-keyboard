{
  lib,
  pkgs,
  rustPlatform,
  pkg-config,
  makeWrapper,
  wayland,
  libxkbcommon,
  fontconfig,
  curl,
  xdg-utils,
}:

let
  guiLibs = import ./gui-libs.nix pkgs;
  manifest = (lib.importTOML ../Cargo.toml).workspace.package;
in
rustPlatform.buildRustPackage {
  pname = "sweet-keyboard";
  version = manifest.version;

  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../crates
      ../data
      ../LICENSE
    ];
  };

  cargoLock.lockFile = ../Cargo.lock;

  cargoBuildFlags = [
    "-p"
    "sweet-keyboard"
    "-p"
    "sweet-keyboard-settings"
  ];

  nativeBuildInputs = [
    pkg-config
    makeWrapper
  ];

  buildInputs = [
    wayland
    libxkbcommon
  ];

  # Tell the settings app that updates are managed by Nix.
  SWEET_KEYBOARD_PACKAGE = "nix";

  postInstall = ''
    install -Dm644 data/sweet-keyboard.desktop "$out/share/applications/sweet-keyboard.desktop"
    substituteInPlace "$out/share/applications/sweet-keyboard.desktop" \
      --replace-fail "Exec=sweet-keyboard toggle" "Exec=$out/bin/sweet-keyboard toggle"

    install -Dm644 data/sweet-keyboard-settings.desktop "$out/share/applications/sweet-keyboard-settings.desktop"
    substituteInPlace "$out/share/applications/sweet-keyboard-settings.desktop" \
      --replace-fail "Exec=sweet-keyboard-settings" "Exec=$out/bin/sweet-keyboard-settings"

    install -Dm644 data/sweet-keyboard.service "$out/lib/systemd/user/sweet-keyboard.service"
    substituteInPlace "$out/lib/systemd/user/sweet-keyboard.service" \
      --replace-fail "ExecStart=%h/.local/bin/sweet-keyboard" "ExecStart=$out/bin/sweet-keyboard"

    install -Dm644 data/99-sweet-keyboard-uinput.rules "$out/lib/udev/rules.d/99-sweet-keyboard-uinput.rules"
    install -Dm644 data/config.example.toml "$out/share/sweet-keyboard/config.example.toml"
    install -Dm644 LICENSE "$out/share/licenses/sweet-keyboard/LICENSE"

    wrapProgram "$out/bin/sweet-keyboard" \
      --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath [ wayland libxkbcommon ]} \
      --prefix PATH : ${lib.makeBinPath [ fontconfig ]}

    wrapProgram "$out/bin/sweet-keyboard-settings" \
      --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath guiLibs} \
      --prefix PATH : "$out/bin:${lib.makeBinPath [ fontconfig curl xdg-utils ]}"
  '';

  meta = {
    description = "Wayland + Fcitx5 on-screen keyboard for Sweet IME and Mozc";
    homepage = "https://github.com/frost-1256/sweet-keyboard";
    license = lib.licenses.mit;
    platforms = lib.platforms.linux;
    mainProgram = "sweet-keyboard";
  };
}
