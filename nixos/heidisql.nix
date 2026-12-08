# HeidiSQL, packaged from the upstream Qt6 x86_64 .tgz.
#
# Not available any other way on NixOS: there is no heidisql in nixpkgs, and
# Flathub carries nothing - upstream publishes the Linux builds as GitHub
# release assets only (heidisql.com itself serves just the Windows installers).
#
# The binary asks for /lib64/ld-linux-x86-64.so.2, which on NixOS is only a
# stub that prints a diagnostic; programs.nix-ld is not enabled here, so NIX_LD
# does not help either. autoPatchelfHook rewrites the interpreter and RPATH to
# store paths, so no FHS layer (nix-ld, steam-run) is involved - and steam-run
# could not have worked regardless, because the one unusual dependency below is
# not in its library set.
#
# Unlike vuescan.nix this is a plain fetchurl: upstream serves each release at
# an immutable, version-tagged GitHub URL, so a pinned hash does not rot.
#
# The tarball is flat - no top-level directory - hence sourceRoot = ".".

{ config, lib, pkgs, ... }:

let
  heidisql = pkgs.stdenv.mkDerivation (finalAttrs: {
    pname = "heidisql";
    version = "12.22";

    src = pkgs.fetchurl {
      url = "https://github.com/HeidiSQL/HeidiSQL/releases/download/v${finalAttrs.version}/build-qt6-v${finalAttrs.version}.tgz";
      sha256 = "4ac33af44f36b581e395674dda5cff38eb0f7a388d3d046dbe7c84bd734c7cd5";
    };

    sourceRoot = ".";

    nativeBuildInputs = with pkgs; [
      autoPatchelfHook
      copyDesktopItems
      makeWrapper
    ];

    # patchelf --print-needed lists exactly three: libQt6Pas.so.6, libX11.so.6
    # and libc.so.6. The Lazarus Qt6 binding is qt6Packages.libqtpas - not a
    # top-level attribute, and named neither qt6Pas nor qt6pas, which is the
    # part worth writing down. It carries Qt6 itself through its own RPATH,
    # which is why qtbase is not listed here. libc comes from stdenv.
    buildInputs = [
      pkgs.qt6Packages.libqtpas
      pkgs.libx11
    ];

    dontConfigure = true;
    dontBuild = true;

    desktopItems = [
      (pkgs.makeDesktopItem {
        name = "heidisql";
        desktopName = "HeidiSQL";
        comment = "Client for MariaDB, MySQL, PostgreSQL, SQLite and SQL Server";
        exec = "heidisql";
        icon = "heidisql";
        categories = [ "Development" "Database" ];
      })
    ];

    # The six functions-*.ini files ship beside the binary and are read at
    # runtime for each supported server type. How they are located could not be
    # determined statically - the binary contains no "functions" string at all,
    # so the names are built at runtime - therefore cover both plausible
    # lookups: keep the executable in the same directory as the files (so a
    # path derived from argv[0] resolves), and --chdir there (so a cwd-relative
    # lookup resolves too). $out/bin/heidisql is the wrapper.
    installPhase = ''
      runHook preInstall

      mkdir -p $out/share/heidisql
      cp heidisql functions-*.ini $out/share/heidisql/
      chmod 755 $out/share/heidisql/heidisql
      cp -r locale $out/share/heidisql/

      makeWrapper $out/share/heidisql/heidisql $out/bin/heidisql \
        --chdir $out/share/heidisql

      install -Dm644 heidisql.png \
        $out/share/icons/hicolor/256x256/apps/heidisql.png
      install -Dm644 README.md $out/share/doc/heidisql/README.md
      install -Dm644 LICENSE   $out/share/doc/heidisql/LICENSE

      runHook postInstall
    '';

    meta = {
      description = "Client for MariaDB, MySQL, PostgreSQL, SQLite and SQL Server";
      homepage = "https://www.heidisql.com/";
      license = lib.licenses.gpl2Only;
      platforms = [ "x86_64-linux" ];
      mainProgram = "heidisql";
    };
  });
in
{
  environment.systemPackages = [ heidisql ];
}
