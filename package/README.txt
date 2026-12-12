LARP Radeon 680M — v1.0.7 development update (not yet released)

This package contains the LARP runtime and launcher, not game files or copyrighted game assets. Provide your own game installation. This project is not affiliated with or endorsed by a game developer or publisher.

QUICK START
1. Unpack the complete ZIP into a new folder.
2. Open launcher.cmd.
3. On the Game tab, choose the folder containing game_scarlett_master.exe. For a Radeon 680M, start with the Series S profile, 1280x720 or 1664x936, FSR and a 30 FPS cap.
4. Keep LARP stream budget (MB) at the manual 2000 MB starting point for the first Radeon 680M run. Preset values are synchronized with the game's F10 Picture settings. In F10, Default follows the launcher for custom values. Automatic is an explicit choice. Start the game and use F9 to watch performance and memory.
5. If F9 shows sustained memory pressure, step down from 2000 MB in 100 MB increments toward 1500 MB in the Game tab or F10. A value that is too low can make resources reload repeatedly. Changes apply at the next start.
6. Use the Troubleshooting tab for advanced launcher options and Controls for bindings. Press F10 in-game for graphics settings; the launcher and F10 share the same settings file.

The first run after an update builds shader and pipeline caches and can take several minutes. Later runs reuse those files.

The stream-budget selector offers 1500, 1600, 1700, 1800, 1900, 2000, 2500, 3977 MB (the game's Series S limit), 6236 MB (Series X limit), and Automatic (the game's own limit). Custom values already in the configuration are shown and preserved. Lower limits can cause repeated resource reloads.

FILES
- options.ini: frame-rate, stream-budget and runtime options read at launch.
- data\: game settings and saves. Keep this folder when updating.
- cache\: compiled shader and pipeline caches; keep it to avoid rebuilding.
- logs\: play.log and system.log for troubleshooting.
- BUILD.txt: exact runtime source commit and hotfix details.
- bin\larp.exe and bin\shader-replace\ belong to the same package; do not mix files from different releases.

To update, unpack the new ZIP into a separate folder, then copy data\, cache\ and game-dir.txt from the old folder. Review options.ini before copying it. Comments and unrelated settings are preserved when the launcher saves options.ini.

The launch scripts series-x.cmd and series-s.cmd start the configured game directly. Add -Intro to keep the intro video. launcher.cmd opens the graphical configuration window. The runner accepts pipeline_background_threads values from 1 to 32 for compatibility with existing options.ini files; the current runtime ignores this setting.

Release 1.0.5 accelerated BCPack texture decoding with runtime-detected AVX2 and a scalar fallback for other CPUs. Release 1.0.6 keeps the configured stream budget fixed and, only after sustained budget refusals with manual texture detail at -2, temporarily requests one coarser streamed-texture band; the manual level returns after 12 seconds without refusals. This fallback may soften streamed textures temporarily and cannot guarantee against crashes caused by unrelated system or driver failures. No RX 580-specific shader/hash lists, executable-address patches, forced memory watchdog or experimental frame-generation defaults are included.
