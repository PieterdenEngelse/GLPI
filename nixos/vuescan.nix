# VueScan (Hamrick), packaged from the x86_64 .tgz.
#
# The upstream README's install steps are FHS-shaped and do not apply here:
# `cp` into /usr/share and /lib/udev/rules.d fails because NixOS ships no such
# tree, and a copy into /usr/bin lands but cannot run - the binary asks for
# /lib64/ld-linux-x86-64.so.2, which on NixOS is only a stub that prints a
# diagnostic. autoPatchelfHook rewrites the interpreter and RPATH to store
# paths instead, so no FHS layer (nix-ld, steam-run) is involved.
#
# The tarball is not redistributable and is 52 MB, so it is kept out of this
# repo via requireFile: the file must be registered in the store once with
#
#   nix-store --add-fixed sha256 /path/to/vuex64-9.8.59.tgz
#
# Upstream serves each release at a version-less URL and replaces it in place,
# which is why this is not a fetchurl - a pinned hash there would rot on the
# next upstream release.
#
# The udev rules are 6394 lines of plain SUBSYSTEMS/ATTRS matches setting
# MODE="0666" on known scanner USB IDs - no RUN or PROGRAM keys - so they are
# shipped in the package and pulled in through services.udev.packages.
#
# Scanner USB access needs nothing else: VueScan carries its own drivers and
# talks to usbfs directly, so hardware.sane is not involved.

{ config, lib, pkgs, ... }:

let
  vuescan = pkgs.stdenv.mkDerivation (finalAttrs: {
    pname = "vuescan";
    version = "9.8.59";

    src = pkgs.requireFile {
      name = "vuex64-${finalAttrs.version}.tgz";
      sha256 = "6d4d819bd6df6cb9785b469bda2ba8487b1fd576e2924d59e39cb6b0ad2d6c0b";
      url = "https://www.hamrick.com/alternate-versions.html";
    };

    nativeBuildInputs = with pkgs; [
      autoPatchelfHook
      wrapGAppsHook3
      copyDesktopItems
    ];

    # Every entry here is a NEEDED of the binary; a strings sweep for dlopen'd
    # sonames turns up nothing beyond this set.
    buildInputs = with pkgs; [
      glib
      gtk3
      gdk-pixbuf
      pango
      cairo
      libpng
      libxkbcommon
      libuuid
      xorg.libX11
      systemdLibs # libudev.so.1
      zlib
      stdenv.cc.cc.lib # libstdc++, libgomp, libgcc_s
    ];

    dontConfigure = true;
    dontBuild = true;

    desktopItems = [
      (pkgs.makeDesktopItem {
        name = "vuescan";
        desktopName = "VueScan";
        comment = "Scanner software supporting a wide range of scanners";
        exec = "vuescan";
        icon = "vuescan";
        categories = [ "Graphics" "Scanning" ];
      })
    ];

    installPhase = ''
      runHook preInstall
      install -Dm755 vuescan     $out/bin/vuescan
      install -Dm644 vuescan.svg $out/share/icons/hicolor/scalable/apps/vuescan.svg
      install -Dm644 vuescan.rul $out/lib/udev/rules.d/60-vuescan.rules
      install -Dm644 README.txt  $out/share/doc/vuescan/README.txt
      runHook postInstall
    '';

    meta = {
      description = "Scanner software supporting a wide range of scanners";
      homepage = "https://www.hamrick.com/";
      license = lib.licenses.unfree;
      platforms = [ "x86_64-linux" ];
      mainProgram = "vuescan";
    };
  });
in
{
  environment.systemPackages = [ vuescan ];

  # Installs 60-vuescan.rules; no reboot needed, udev reloads on activation.
  services.udev.packages = [ vuescan ];
}
