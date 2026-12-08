{
  stdenv,
  lib,
  buildFHSEnv,
  fetchurl,
  requireFile,
  # Alphabetic ordering below
  alsa-lib,
  at-spi2-atk,
  at-spi2-core,
  atk,
  brotli,
  bzip2,
  cairo,
  cups,
  curl,
  dbus,
  dconf,
  dpkg,
  expat,
  fontconfig,
  freetype,
  gcc-unwrapped,
  gdk-pixbuf,
  glib,
  glibc,
  gsettings-desktop-schemas,
  gst_all_1,
  gtk3,
  harfbuzz,
  libdrm,
  libgbm,
  libglvnd,
  libkrb5,
  libnotify,
  libpulseaudio,
  libudev0-shim,
  libx11,
  libxcb,
  libxcomposite,
  libxdamage,
  libxext,
  libxfixes,
  libxkbcommon,
  libxrandr,
  makeWrapper,
  noto-fonts-cjk-sans,
  nspr,
  nss,
  pango,
  pipewire,
  # The six libxcb-* helper libraries have dashes in their attribute names, which
  # cannot appear in a Nix formal parameter list, so they are reached through the
  # package set instead of being destructured like everything else above.
  pkgs,
  pulseaudio,
  wrapGAppsHook3,
  xdg-utils,
  xfce4-exo,
  wayland,
  xkeyboard_config,
  zlib,
  zstd,

  # The .deb is pinned by CONTENT HASH, never by a path. Euro-Office publishes
  # no desktop release assets (DesktopEditors and desktop-apps both have zero
  # releases as of 2026-10-03), so the only prebuilt package is a GitHub Actions
  # artifact — and artifact downloads need authentication Nix's fetchers cannot
  # supply, on a URL that expires 2026-12-31.
  #
  # Pinning by hash is what makes that survivable: the expiring URL is not part
  # of the build at all. Once the .deb is in the store, the hash reproduces this
  # build forever, and if the store entry is ever garbage collected requireFile
  # fails with instructions for restoring it from your own copy rather than
  # silently building something else. Get the hash from ./probe.sh.
  debHash,
  version,
  debName ? "euro-office-euro-office_amd64.deb",

  # Set this once the .deb lives somewhere you control, and the build fetches it
  # automatically instead of requiring a manual store add — the same pin, minus
  # the manual step. The hash is unchanged, so switching costs nothing and a
  # mirror serving the wrong bytes fails the build instead of being trusted.
  mirrorUrl ? null,

  # A browser for the sandbox. The editors ask the desktop to open URLs (Help ->
  # Suggest a Feature, help pages, plugin downloads), and inside the FHS env that
  # goes nowhere by default: xdg-open resolves ~/.config/mimeapps.list to
  # google-chrome.desktop, then cannot find it, because the browser lives in the
  # user profile and the sandbox only exposes its own /usr/share/applications.
  #
  # Passing a browser here puts its binary and its .desktop inside the sandbox and
  # sets BROWSER, which xdg-open consults first. Left null the package works
  # exactly as before, minus working links - no browser is baked in by default.
  browser ? null,
}:
let

  # Note on fonts: the editors do not bundle the unfree metric-compatible
  # fonts. Drop arial.ttf, calibri.ttf, cour.ttf, symbol.ttf, times.ttf and
  # wingding.ttf into ~/.local/share/fonts/ or the default templates and
  # bullet points render wrong. Same caveat as nixpkgs' onlyoffice package.

  # The libraries the vendor binaries need from outside their own tree, derived
  # from the DT_NEEDED entries of every ELF in the package minus the sonames it
  # bundles itself. These go into the FHS env rather than into buildInputs,
  # because nothing here is patched — see the note on autoPatchelf below.
  vendorLibs = [
    alsa-lib
    at-spi2-atk
    at-spi2-core
    atk
    brotli
    bzip2
    cairo
    cups
    dbus
    dconf
    expat
    fontconfig
    freetype
    gcc-unwrapped.lib
    gdk-pixbuf
    glib
    glibc
    gsettings-desktop-schemas
    gst_all_1.gst-plugins-base
    gst_all_1.gstreamer
    gtk3
    harfbuzz
    libdrm
    libgbm
    libglvnd # libEGL / libGL / libGLX / libOpenGL
    libkrb5 # libgssapi_krb5, wanted by libQt6Network
    libnotify
    libpulseaudio
    libudev0-shim
    libx11
    libxcb
    libxcomposite
    libxdamage
    libxext
    libxfixes
    libxkbcommon
    libxrandr
    nspr
    nss
    pango
    pipewire # qt.multimedia probes pipewire-0.3 at runtime
    pulseaudio
    wayland
    zlib
    zstd

    # The editors shell out to the desktop to open links (Help -> Suggest a
    # Feature, help pages, plugin downloads). Without these the call fails
    # silently and focus just returns to the document.
    #
    # xdg-open reads ~/.config/mimeapps.list, which resolves https to
    # xfce4-web-browser.desktop, whose Exec is `exo-open --launch WebBrowser` -
    # so both links in that chain have to exist inside the sandbox. Chrome
    # itself does not: its .desktop Exec is an absolute /nix/store path and
    # bwrap binds /nix through.
    xdg-utils
    xfce4-exo
    # The xorg.* package set is deprecated in nixpkgs, which warns on every
    # eval that xorg.xcbutil and friends are now libxcb-util and friends. These
    # are the current names, so the package does not ride on aliases that a
    # future nixpkgs bump will drop. libx11 above already covers what
    # xorg.libX11 pointed at.
    pkgs."libxcb-cursor"
    pkgs."libxcb-image"
    pkgs."libxcb-keysyms"
    pkgs."libxcb-render-util"
    pkgs."libxcb-util"
    pkgs."libxcb-wm"
  ];

  derivation = stdenv.mkDerivation {
    pname = "euro-office-desktopeditors";
    inherit version;

    # Either way the result is the same store path, because both are pinned to
    # debHash. The name keeps its .deb suffix so dpkg's setup hook recognises it
    # in unpackPhase.
    src =
      if mirrorUrl != null then
        fetchurl {
          name = debName;
          url = mirrorUrl;
          hash = debHash;
        }
      else
        requireFile {
          name = debName;
          hash = debHash;
          message = ''
            ${debName} is not in the Nix store, and cannot be downloaded
            automatically: Euro-Office ships no desktop release asset, so the
            only prebuilt package is a GitHub Actions artifact behind an
            authenticated download.

            If you kept the .deb, restore it with:

              nix-store --add-fixed sha256 /path/to/${debName}

            If you did not, fetch a fresh artifact while logged into GitHub:

              github.com/Euro-Office/DesktopEditors
                -> Actions -> latest "Build (Windows/Linux/macOS)" run
                -> artifact linux-packages-euro-office-amd64

            then run ./probe.sh on it. Note that a newer artifact will NOT match
            debHash: that is the pin working as intended, not a failure. Verify
            the new build, then update debHash from the probe output.

            See ~/euro-office-desktopeditors/README.md.
          '';
        };

    nativeBuildInputs = [
      dpkg
      makeWrapper
      wrapGAppsHook3
    ];

    buildInputs = [
      dconf
      gsettings-desktop-schemas
      gtk3
    ];

    # NOT patched, deliberately, and this is the whole reason the package is
    # shaped around an FHS env instead of autoPatchelfHook.
    #
    # autoPatchelf produces a binary that dies at startup with
    #
    #   DesktopEditors: symbol lookup error: undefined symbol: XXXXXX,
    #   version GLIBC_2.2.5
    #
    # Comparing symbol tables shows why: the vendor binary's undefined symbols
    # are intact, while the patched one has gained a symbol literally named
    # XXXXXX@GLIBC_2.2.5 that does not exist upstream. patchelf corrupted a name
    # in .dynstr while rewriting it — XXXXXX is its padding pattern — and the
    # count of undefined symbols is identical (1563) either side, so a real name
    # was overwritten rather than one added.
    #
    # Patching is also unnecessary here. The package bundles its entire world
    # (Qt 6.10.1, CEF, ICU) and the vendor launcher already points
    # LD_LIBRARY_PATH at its own directory, so it only needs a Debian-shaped
    # filesystem for the externals in vendorLibs above — which is exactly what
    # buildFHSEnv provides. Running it unmodified is both the fix and what
    # upstream intends.
    dontAutoPatchelf = true;

    # dontAutoPatchelf alone still leaves stdenv's own patchELF fixup running
    # patchelf --shrink-rpath over every ELF. That pass is what made the
    # installed binary differ from the vendor one even after autoPatchelf was
    # disabled, and it rewrites the same .dynstr that got corrupted above. There
    # is nothing for it to shrink in an unpatched vendor blob, so turn it off and
    # keep the binaries byte-identical to the .deb.
    dontPatchELF = true;

    # Nothing here is ours to strip, and running strip over a 1.4 GB vendor blob
    # with a hand-rolled CEF build in it is risk for no gain.
    dontStrip = true;

    dontWrapQtApps = true;

    # The app directory is found via the DesktopEditors binary rather than by
    # globbing a known name. ONLYOFFICE ships opt/onlyoffice/desktopeditors;
    # this rebrand ships opt/euro-office/euro-office, and the binary's name is
    # the one thing the rebrand kept. Keeping the detection means a future
    # rename is a non-event, and a layout change fails loudly instead of
    # silently installing nothing.
    installPhase = ''
      runHook preInstall

      mkdir -p $out/{bin,lib,share}

      appBin=$(find opt -type f -name DesktopEditors | head -1)
      if [ -z "$appBin" ]; then
        echo "ERROR: no DesktopEditors binary under opt/ in the .deb. Found:"
        find opt -maxdepth 3 -print 2>/dev/null || echo "  (no opt/ directory at all)"
        exit 1
      fi
      appDir=$(dirname "$appBin")
      # opt/euro-office/euro-office -> /opt/euro-office/, so that rewriting the
      # prefix to $out/share/ lands on the directory moved below, whose basename
      # is preserved.
      vendorPrefix="/$(dirname "$appDir")/"
      echo "detected app dir: $appDir (vendor prefix $vendorPrefix)"

      mv usr/bin/* $out/bin
      mv usr/share/* $out/share/
      mv "$appDir" $out/share

      # The launcher hardcodes the vendor prefix in APP_PATH, in LD_PRELOAD for
      # libcef.so, and again in the document-template source path. Rewrite every
      # occurrence to where the app actually lives now.
      for f in $out/bin/*; do
        if [ -f "$f" ] && grep -Iq "$vendorPrefix" "$f" 2>/dev/null; then
          echo "rewriting $vendorPrefix -> $out/share/ in $(basename "$f")"
          substituteInPlace "$f" --replace-fail "$vendorPrefix" "$out/share/"
          launcher=$(basename "$f")
        fi
      done
      if [ -z "''${launcher:-}" ]; then
        echo "ERROR: no script in usr/bin referenced $vendorPrefix. usr/bin held:"
        ls -l $out/bin
        exit 1
      fi

      # A brand-independent entry point, so the FHS wrapper's runScript below
      # does not need to know what the rebranded launcher is called.
      if [ "$launcher" != "euro-office-desktopeditors" ]; then
        ln -s "$out/bin/$launcher" $out/bin/euro-office-desktopeditors
      fi
      ln -s "$out/share/$(basename "$appDir")/DesktopEditors" $out/bin/DesktopEditors

      # Unlike ONLYOFFICE's .deb, this one already ships a proper
      # usr/share/icons/hicolor tree, moved into place above, so there is no
      # icon linking to do. Warn rather than fail if that ever changes: a
      # missing icon is cosmetic.
      if [ ! -d $out/share/icons/hicolor ]; then
        echo "WARNING: no hicolor icon tree; the launcher will have no icon"
      fi

      runHook postInstall
    '';

    preFixup = ''
      gappsWrapperArgs+=(
        --set QT_XKB_CONFIG_ROOT "${xkeyboard_config}/share/X11/xkb" \
        --set QTCOMPOSE "${libx11.out}/share/X11/locale" \
        --set QT_QPA_PLATFORM "xcb"
        # The bundled Qt 6 build carries EglFS and wayland integrations, but
        # this host's Xfce session is X11, so pin xcb rather than letting Qt
        # guess and fail on a missing compositor.
      )
    '';
  };

in

# Everything the binaries need from outside their own tree is supplied here
# rather than linked in, because the ELFs are left unmodified (see
# dontAutoPatchelf above). The editors also shell out to /usr/bin/curl to fetch
# plugins, and discover fonts from /usr/share/fonts, both of which an FHS env is
# the natural answer to.
#
# Note on what is absent: the bundled Qt ships sqldrivers/libqsql*.so plugins
# for Postgres, MySQL, ODBC, Firebird, Mimer and Oracle, plus a
# libQt6Quick3DSpatialAudio that upstream shipped without its own Quick3D and
# ShaderTools libraries. None are provided. An offline document editor has no
# use for six database clients, and supplying Quick3D separately would mix a
# second Qt 6 into a bundled-Qt 6 app. Those plugins simply will not load.
buildFHSEnv {
  inherit (derivation) pname version;

  targetPkgs =
    pkgs':
    vendorLibs
    ++ [
      curl
      derivation
      noto-fonts-cjk-sans
    ]
    ++ lib.optional (browser != null) browser;

  # xdg-open checks $BROWSER before consulting mimeapps.list, so this short-
  # circuits the whole desktop-file lookup that fails inside the sandbox.
  extraBwrapArgs = lib.optionals (browser != null) [
    "--setenv" "BROWSER" (lib.getExe browser)
  ];

  runScript = "/bin/euro-office-desktopeditors";

  extraInstallCommands = ''
    mkdir -p $out/share
    ln -s ${derivation}/share/icons $out/share
    cp -r ${derivation}/share/applications $out/share

    # Point the .desktop entry at the FHS wrapper rather than the inner
    # derivation's launcher, which cannot run outside the FHS env. The file name
    # and its Exec= lines are brand-dependent, so glob for it and rewrite the
    # /usr/bin path. substituteInPlace rewrites every occurrence, which matters
    # here: besides the main Exec= there are four Desktop Action entries
    # (--new:word, --new:cell, --new:slide, --new:form) carrying the same path.
    chmod -R u+w $out/share/applications
    for d in $out/share/applications/*.desktop; do
      exec_path=$(sed -n 's/^Exec=\([^ ]*\).*/\1/p' "$d" | head -1)
      case "$exec_path" in
        /usr/bin/*)
          substituteInPlace "$d" \
            --replace-fail "$exec_path" "$out/bin/euro-office-desktopeditors"
          ;;
      esac
    done
  '';

  meta = {
    description = "Euro-Office desktop editors: text, spreadsheet and presentation editors for local documents";
    longDescription = ''
      Desktop editors from Euro-Office, the European sovereignty fork of
      ONLYOFFICE backed by Nextcloud, Ionos and others.

      Built from a .deb pinned by content hash, which must be in the Nix store
      or reachable at mirrorUrl: Euro-Office publishes no desktop release
      assets, so the only binary available is a GitHub Actions artifact. See
      ./probe.sh and ./README.md.
    '';
    homepage = "https://github.com/Euro-Office/DesktopEditors";
    changelog = "https://github.com/Euro-Office/DesktopEditors/blob/main/CHANGELOG.md";
    platforms = [ "x86_64-linux" ];
    sourceProvenance = with lib.sourceTypes; [ binaryNativeCode ];
    license = lib.licenses.agpl3Plus;
    mainProgram = "euro-office-desktopeditors";
  };
}
