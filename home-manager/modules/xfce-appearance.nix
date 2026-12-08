{ pkgs, ... }:

# Desktop appearance that is not the panel's layout: the icon theme carrying
# the battery artwork, the rainbow cursor theme, and workspace names.

let
  # Colloid's filled battery icons, re-filed under the names the power-manager
  # plugin actually asks for. The plugin wants the GNOME symbolic names
  # (battery-level-60-symbolic and friends); Colloid ships the same artwork as
  # battery-060.svg, so pointing the desktop at Colloid wholesale would still
  # not line those two up. This renames rather than redraws.
  #
  # Only battery and ac-adapter names are present and the theme inherits
  # Adwaita, so every other icon on the desktop still resolves to Adwaita
  # exactly as it did before. status/24 is the source -- note status/, not the
  # panel/ directory Papirus and Tela use -- at the panel's own icon-size of
  # 24, so nothing gets rescaled. Colloid-Dark rather than Colloid, to match
  # the dark panel.
  #
  # Colloid hard-codes its fills (#dedede, and #d33636 for the low states)
  # rather than using the ColorScheme-* classes Papirus and Tela carry. So
  # these icons cannot be retinted by the GTK theme: they assume a dark panel,
  # which is what panels/dark-mode sets. Flip the panel to light and the
  # battery goes nearly invisible.
  #
  # The SVGs are copied rather than symlinked. That keeps colloid-icon-theme a
  # build input only, instead of dragging it into the profile closure.
  batteryIconIndex = pkgs.writeText "index.theme" ''
    [Icon Theme]
    Name=Adwaita-Battery
    Comment=Adwaita, with Colloid battery and AC icons
    Inherits=Adwaita,hicolor
    Directories=scalable/status,scalable/devices

    [scalable/status]
    Context=Status
    Type=Scalable
    MinSize=8
    Size=24
    MaxSize=512

    [scalable/devices]
    Context=Devices
    Type=Scalable
    MinSize=8
    Size=24
    MaxSize=512
  '';

  batteryIconTheme = pkgs.runCommand "adwaita-battery-icons" { } ''
    src=${pkgs.colloid-icon-theme}/share/icons/Colloid-Dark/status/24
    theme=$out/share/icons/Adwaita-Battery
    status=$theme/scalable/status
    devices=$theme/scalable/devices
    mkdir -p "$status" "$devices"

    # The eleven charge steps, in each of the three states the plugin
    # distinguishes. plugged-in reuses the charging artwork: Colloid draws no
    # separate plugged-in-but-not-charging icon, and an Adwaita fallback here
    # would show a stray outline battery mid-set.
    for n in 0 10 20 30 40 50 60 70 80 90 100; do
      pad=$(printf '%03d' "$n")
      cp "$src/battery-$pad.svg"          "$status/battery-level-$n-symbolic.svg"
      cp "$src/battery-$pad-charging.svg" "$status/battery-level-$n-charging-symbolic.svg"
      cp "$src/battery-$pad-charging.svg" "$status/battery-level-$n-plugged-in-symbolic.svg"
    done
    # Colloid has no battery-100-charged; full-charged is the same state under
    # its other naming convention. Papirus shipped both, so this line differs
    # from the obvious one-to-one mapping.
    cp "$src/battery-full-charged.svg" "$status/battery-level-100-charged-symbolic.svg"

    # The older coarse names, covered for the same reason: cheap, and leaving
    # one out means a single Adwaita icon surfacing at some charge level.
    cp "$src/battery-full-charged.svg"     "$status/battery-full-charged-symbolic.svg"
    cp "$src/battery-full-charging.svg"    "$status/battery-full-charging-symbolic.svg"
    cp "$src/battery-full.svg"             "$status/battery-full-symbolic.svg"
    cp "$src/battery-good.svg"             "$status/battery-good-symbolic.svg"
    cp "$src/battery-good-charging.svg"    "$status/battery-good-charging-symbolic.svg"
    cp "$src/battery-low.svg"              "$status/battery-low-symbolic.svg"
    cp "$src/battery-low-charging.svg"     "$status/battery-low-charging-symbolic.svg"
    cp "$src/battery-caution.svg"          "$status/battery-caution-symbolic.svg"
    cp "$src/battery-caution-charging.svg" "$status/battery-caution-charging-symbolic.svg"
    cp "$src/battery-empty.svg"            "$status/battery-empty-symbolic.svg"
    cp "$src/battery-empty-charging.svg"   "$status/battery-empty-charging-symbolic.svg"
    cp "$src/battery-missing.svg"          "$status/battery-missing-symbolic.svg"
    cp "$src/battery-caution.svg"          "$status/battery-action-symbolic.svg"
    cp "$src/battery-full.svg"             "$status/battery-symbolic.svg"
    cp "$src/ac-adapter.svg"               "$devices/ac-adapter-symbolic.svg"

    cp ${batteryIconIndex} "$theme/index.theme"

    # Without a cache GTK falls back to scanning the directories, which works
    # but is checked on every icon lookup. The theme is tiny, so build one.
    ${pkgs.gtk3}/bin/gtk-update-icon-cache --force --quiet "$theme"
  '';

  # Adwaita's cursors, recoloured. Adwaita draws a black body inside a white
  # outline; lighten-compositing a vertical rainbow under the cursor's own
  # luminance (per channel max) floods that black body with colour and leaves
  # the white outline white. Multiply would invert the result -- a rainbow
  # outline around a still-black body -- which nearly vanishes against a dark
  # panel. Alpha is copied back from the source, so the drop shadow and the
  # anti-aliased edges are untouched.
  #
  # Recoloured rather than swapped for a packaged colourful theme: every
  # colour theme in nixpkgs is a single accent colour, and recolouring keeps
  # all 63 cursor names, six nominal sizes, hotspots and the 60-frame wait and
  # progress animations exactly as upstream ships them.
  rainbowCursorTheme = pkgs.runCommand "adwaita-rainbow-cursors" {
    nativeBuildInputs = [ pkgs.xcur2png pkgs.xcursorgen pkgs.imagemagick ];
  } ''
    src=${pkgs.adwaita-icon-theme}/share/icons/Adwaita/cursors
    theme=$out/share/icons/Adwaita-Rainbow
    cursors=$theme/cursors
    work=$(mktemp -d)
    export TMPWORK=$work
    mkdir -p "$cursors"

    # Seven 1x1 swatches stacked, then stretched smoothly: each cursor runs red
    # at the top through violet at the bottom.
    magick -size 1x1 \
      xc:'#ff3b30' xc:'#ff9500' xc:'#ffd60a' xc:'#34c759' \
      xc:'#0a84ff' xc:'#5e5ce6' xc:'#bf5af2' \
      -append +repage "$work/strip.png"
    for s in 24 30 36 48 64 72 96; do
      magick "$work/strip.png" -filter Cubic -resize "''${s}x''${s}!" +repage \
        "$work/grad-$s.png"
    done

    cat > "$work/recolor" <<'EOF'
    #!/bin/sh
    s=$1; f=$2
    magick "$f" -write mpr:src +delete \
      mpr:src -alpha off -colorspace gray -colorspace sRGB -write mpr:lum +delete \
      "$TMPWORK/grad-$s.png" mpr:lum -compose Lighten -composite \
      \( mpr:src -alpha extract \) -compose CopyOpacity -composite "$f"
    EOF
    chmod +x "$work/recolor"

    # xcur2png writes its -d prefix into column 4 of the config, so the paths
    # there are already usable as-is. Line 1 is the column header.
    : > "$work/joblist"
    names=""
    for f in "$src"/*; do
      [ -L "$f" ] && continue
      n=$(basename "$f")
      names="$names $n"
      mkdir -p "$work/$n"
      xcur2png -d "$work/$n" -c "$work/$n/in.conf" "$f" > /dev/null 2>&1
      tail -n +2 "$work/$n/in.conf" | awk '{print $1, $4}' >> "$work/joblist"
    done

    # Around 900 PNGs: 33 cursors at six sizes, plus wait and progress at 60
    # frames per size. One magick process each, so run them in parallel.
    xargs -P "$NIX_BUILD_CORES" -L1 "$work/recolor" < "$work/joblist"

    for n in $names; do
      : > "$work/$n/out.conf"
      : > "$work/$n/extra64.conf"
      # Adwaita ships 24/30/36/48/72/96 and nothing at 64. libXcursor does not
      # scale -- it picks the nearest available size and draws it at that pixel
      # size -- so a requested 64 would silently come out as the 72px artwork.
      # Downscaling the 96px frames gives 64 an exact match, hotspot scaled to
      # suit.
      tail -n +2 "$work/$n/in.conf" | while read -r size xhot yhot png delay; do
        printf '%s\t%s\t%s\t%s\t%s\n' "$size" "$xhot" "$yhot" "$png" "$delay" \
          >> "$work/$n/out.conf"
        if [ "$size" = 96 ]; then
          small=''${png%.png}-64.png
          magick "$png" -filter Lanczos -resize 64x64 +repage "$small"
          printf '%s\t%s\t%s\t%s\t%s\n' 64 \
            "$(( (xhot * 64 + 48) / 96 ))" "$(( (yhot * 64 + 48) / 96 ))" \
            "$small" "$delay" >> "$work/$n/extra64.conf"
        fi
      done
      # Appended as one block rather than interleaved, so the 64px frames stay
      # in the order libXcursor plays them in.
      cat "$work/$n/extra64.conf" >> "$work/$n/out.conf"
      xcursorgen "$work/$n/out.conf" "$cursors/$n"
    done

    # The 28 aliases (arrow -> default and friends) are symlinks upstream;
    # recreate them instead of duplicating the artwork.
    for f in "$src"/*; do
      [ -L "$f" ] || continue
      ln -s "$(readlink "$f")" "$cursors/$(basename "$f")"
    done

    cat > "$theme/index.theme" <<'EOF'
    [Icon Theme]
    Name=Adwaita-Rainbow
    Comment=Adwaita cursors with a rainbow fill
    Inherits=Adwaita
    EOF
    cp "$theme/index.theme" "$theme/cursor.theme"
  '';
in
{
  xfconf.settings = {
    xsettings = {
      # Selects the Adwaita-Battery theme built above. This has to be set
      # explicitly: the key was previously unset, and an unset IconThemeName
      # means GTK uses plain "Adwaita", so the override would never be
      # consulted. Everything non-battery still comes from Adwaita via
      # Inherits=, so this is not a desktop-wide theme change.
      "Net/IconThemeName" = "Adwaita-Battery";

      # Bigger pointer, for touchpad use. Two keys, and the theme one is not
      # optional: CursorThemeName was "default", and no theme by that name is
      # installed anywhere on XCURSOR_PATH -- so Xcursor fell back to its
      # fixed-size built-in cursors and the size key had little effect. Naming
      # a real theme is what makes the size apply.
      #
      # 36, and the rainbow recolour of Adwaita built above. Pick from the
      # sizes the theme actually contains -- 24/30/36/48/72/96 from upstream
      # plus the generated 64 -- because libXcursor snaps to the nearest one
      # and does not scale. An in-between number is not an error, it just
      # silently renders as its nearest neighbour: 38 and 40 both come out as
      # this same 36.
      #
      # Was 64. 36 is the native size nearest 40% down from that (43% smaller),
      # which is why the generated 64px set is left in the theme rather than
      # the size being chased with another build. screen-scale.nix downscales a
      # 120% virtual framebuffer on top, so what lands on the glass is 1/1.2 of
      # the nominal -- 30px here.
      "Gtk/CursorThemeName" = "Adwaita-Rainbow";
      "Gtk/CursorThemeSize" = 36;
    };

    xfwm4 = {
      "general/workspace_names" = [ "WS 1" "WS 2" "WS 3" "WS 4" ];
    };
  };

  # Linked as a whole directory, not file by file: the theme is self
  # contained and nothing else writes into it.
  xdg.dataFile."icons/Adwaita-Battery".source =
    "${batteryIconTheme}/share/icons/Adwaita-Battery";

  xdg.dataFile."icons/Adwaita-Rainbow".source =
    "${rainbowCursorTheme}/share/icons/Adwaita-Rainbow";
}
