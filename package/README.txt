LARP Radeon 680M — release 1.0.3

This package contains the LARP runtime and launcher, not game files or copyrighted game assets. Provide your own game installation. This project is not affiliated with or endorsed by a game developer or publisher.

QUICK START
1. Unpack the complete ZIP into a new folder.
2. Open launcher.cmd.
3. On the Start tab, choose the folder containing game_scarlett_master.exe. For a Radeon 680M, start with the Series S profile, 1280x720 or 1664x936, FSR and a 30 FPS cap.
4. Keep the manual 2000 MB Streamed resource budget for the first Radeon 680M run. The same setting appears in-game on F10's Picture page as LARP stream budget (MB); F10 Default follows the launcher. Automatic is available only as an explicit choice. Start the game and use F9 to watch performance and memory.
5. If F9 shows sustained memory pressure, open Problems or select LARP stream budget (MB) in F10 and try a lower limit. F10 changes apply on the next start. A value that is too low can make textures or geometry reload repeatedly. This option never terminates the game.
6. Press F10 in-game for graphics settings. Changes are saved and shared with the launcher's Graphics tab.

The first run after an update builds shader and pipeline caches and can take several minutes. Later runs reuse those files.

The Problems tab and F10's Picture page expose the streamed-resource budget. F10 labels it LARP stream budget (MB), lists 2000 MB (the manual 680M starting point), 1500 MB, 2500 MB, 3977 MB (the game's Series S limit), 6236 MB (Series X limit) and Automatic (the game's own limit). F10 Default follows the launcher's options.ini; any custom launcher value is shown and preserved until changed. Use lower limits only after checking F9; too low can cause repeated resource reloads.

FILES
- options.ini: frame-rate and streamed-resource options read at launch.
- data\: game settings and saves. Keep this folder when updating.
- cache\: compiled shader and pipeline caches; keep it to avoid rebuilding.
- logs\: play.log and system.log for troubleshooting.
- BUILD.txt: exact source commit and build details.
- bin\larp.exe and bin\shader-replace\ belong to the same package; do not mix files from different releases.

To update, unpack the new ZIP into a separate folder, then copy data\, cache\ and game-dir.txt from the old folder. Review options.ini before copying it, because older options may not exist in a newer package.

The launch scripts series-x.cmd and series-s.cmd start the configured game directly. Add -Intro to keep the intro video. launcher.cmd provides the graphical configuration window.

Release 1.0.3 includes the UMA fix that preserves manually selected texture detail under memory pressure. Automatic adaptive texture reduction remains available. No RX 580-specific shader/hash lists, executable-address patches, forced memory watchdog or experimental frame-generation defaults are included.
