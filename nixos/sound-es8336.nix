# Internal speakers on this Huawei BOHB-WAX9 (ES8336 codec behind Intel SOF).
#
# Two independent defects, both diagnosed on 2026-10-02. Audio had never
# worked on this install; the digital path was always fine (PCM RUNNING,
# hw_ptr advancing at 48 kHz, correct routing) and both faults were analog.
#
# 1. The board's two amplifier-enable GPIOs are reversed relative to what
#    the driver assumes. sof_es8336.c carries a DMI quirk for this board:
#
#      DMI_MATCH(DMI_BOARD_NAME, "BOHB-WAX9-PCB-B2"),
#      .driver_data = SOF_ES8336_HEADPHONE_GPIO | SOC_ES8336_HEADSET_MIC1
#
#    = 0x180, plus ENABLE_DMIC (0x20) added from the NHLT tables, which is
#    the "quirk mask 0x1a0" the kernel logs. In that HEADPHONE_GPIO branch:
#
#      if (quirk & SOF_ES8336_SPEAKERS_EN_GPIO1_QUIRK)
#              gpio_mapping = acpi_enable_both_gpios;           // speakers -> GpioIo 0
#      else
#              gpio_mapping = acpi_enable_both_gpios_rev_order; // speakers -> GpioIo 1
#
#    With the stock 0x1a0, speakers-enable lands on GpioIo index 1 (gpio-47)
#    and headphone-enable on index 0 (gpio-48). This board's speaker
#    amplifier is on index 0, which is why enabling the *headphone* path made
#    the built-in speakers play while the Speaker device stayed silent.
#    Adding BIT(4) = 0x10 selects acpi_enable_both_gpios and puts
#    speakers-enable back on index 0.
#
#    The flag name is misleading: inside the HEADPHONE_GPIO branch,
#    SPEAKERS_EN_GPIO1 selects GpioIo *0*, not 1.
#
# 2. UCM's BootSequence is not in effect. alsa-ucm-conf's
#    Intel/sof-essx8336/sof-essx8336.conf sets both
#    'Left/Right Headphone Mixer L/R DAC Switch' on, but they come up off on
#    every boot. HiFi.conf routes the speakers through that same mixer -
#    "the es8316 only has a HP-amp which is muxed to the speaker or to the
#    headpones output" - so with them off the analog path is cut while the
#    PCM still reports RUNNING. There is no alsa-restore service and no
#    /var/lib/alsa/asound.state on this install, so nothing persisted them.
#
# 3. The SAME dead BootSequence also leaves the two analog VOLUMES at the
#    driver minimum, and that went unnoticed until 2026-11-27 because
#    WirePlumber was papering over it. sof-essx8336.conf's BootSequence sets
#
#      cset "name='Headphone Mixer Volume' 100%"
#      cset "name='DAC Playback Volume' 60%"
#
#    and HiFi.conf gives the Speaker device PlaybackMixerElem
#    "Headphone Mixer" plus PlaybackMasterElem "DAC". So as long as
#    WirePlumber drove the hardware, every touch of the volume slider wrote
#    nonzero values into both elements and the missing BootSequence stayed
#    invisible - DAC measured 99% on 2026-11-12 for exactly that reason.
#
#    Then api.alsa.soft-mixer = true (user-level, 2026-11-25,
#    ~/.config/wireplumber/wireplumber.conf.d/50-essx8336-soft-mixer.conf)
#    told WirePlumber to stop touching the hardware, deliberately: the
#    "Headphone Mixer" element has only ELEVEN steps and PipeWire's cubic
#    curve put everything below slider 0.63 on index 0. Nothing has written
#    those two controls since. The 2026-11-27 14:51 boot was the first reboot
#    after that change and the speakers were dead silent from the first
#    second: 'DAC' 0/192 (-99999.99 dB, mute) and 'Headphone Mixer' 0/11
#    (-12.00 dB), while the digital path measured perfect - PCM RUNNING,
#    appl_ptr 1-2k ahead of hw_ptr and both advancing 246k frames per 5 s.
#
#    So the volume half of the BootSequence is replayed here too. With
#    soft-mixer on, hardware at MAXIMUM is the correct setting and not merely
#    a safe one: attenuation is done in software at full float resolution, so
#    100% here is what makes the slider linear-feeling and clip-free. UCM's
#    own 60% for the DAC predates soft-mixing and would just throw away 8 dB
#    of headroom.
#
#    KNOWN LIMIT: this is a boot-time oneshot, so anything that reinitialises
#    the codec mid-session (a resume that resets it) can zero these again.
#    That has not been observed; if silence ever returns WITHOUT a reboot,
#    read these two controls first - it is one amixer call to confirm.
{ config, lib, pkgs, ... }:

{
  boot.extraModprobeConfig = ''
    options snd_soc_sof_es8336 quirk=0x1b0
  '';

  systemd.services.es8336-open-hpmixer = {
    description = "Open ES8336 headphone-mixer DAC path (internal speakers)";
    after = [ "sound.target" ];
    wantedBy = [ "multi-user.target" ];
    serviceConfig = {
      Type = "oneshot";
      RemainAfterExit = true;
    };
    # The card is created asynchronously by the SOF probe, which can land
    # well after multi-user.target, so poll for the control device rather
    # than racing it.
    script = ''
      amixer=${pkgs.alsa-utils}/bin/amixer
      for i in $(seq 1 30); do
        if $amixer -c sofessx8336 cget name='Left Headphone Mixer Left DAC Switch' >/dev/null 2>&1; then
          $amixer -c sofessx8336 -q cset name='Left Headphone Mixer Left DAC Switch' on
          $amixer -c sofessx8336 -q cset name='Right Headphone Mixer Right DAC Switch' on
          # The volume half of the same dead BootSequence - see note 3. These
          # are simple-control names, hence sset: 'DAC' is 0-192 and
          # 'Headphone Mixer' is 0-11, and both come up at 0 = silent.
          $amixer -c sofessx8336 -q sset 'DAC' 100%
          $amixer -c sofessx8336 -q sset 'Headphone Mixer' 100%
          echo "ES8336: headphone-mixer DAC path opened, analog volumes pinned at maximum"
          exit 0
        fi
        sleep 1
      done
      echo "ES8336: card sofessx8336 did not appear within 30s" >&2
      exit 1
    '';
  };
}
