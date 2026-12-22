# Changelog

## 0.4.1

- Start in English regardless of the operating system language when no language preference is stored. This also applies to older settings files without a language field.
- List English first in Settings → Appearance → Language. Preserve the saved language, including Russian, across updates.

## 0.4.0

- Check GitHub for stable releases on startup and every 24 hours. Automatic mode downloads the matching Windows archive, verifies it against SHA256SUMS and installs it in the background. Existing users who disabled checks stay in Manual mode.
- Added Automatic, Notify and Manual modes. Manual checks include skipped releases and always require an explicit install action. Enabling preview releases also requires confirmation for every installation.
- Show download progress, installation errors and restart actions below the workspace. Review notes, skip or restore a version, retry a failed installation or defer restart from Settings.
- Block window closure during installation. Wait for file operations and unresolved preset edits before allowing restart, warn about session loss and close the current window only after the replacement process starts.
- Added workspace tabs, preset selection markers, expandable preset fields, color-coded RGBA labels, inline toggles and segmented channel, format and resolution controls.
- Added Ctrl+F to filter presets, batch materials and atlas files without changing export selection. Added empty-state guidance, accessible icon labels and contextual help in Settings.
- Resize channel and atlas previews with the window. Keep the output filename and export action visible while scrolling through channel packing options. Updated atlas layout, crop and channel controls for image and material workflows.

## 0.3.0

- Migrated the Windows application from eframe to anvil-gpui 0.2.0. Pinned Rust 1.100.1 and switched to the UI-independent updater.
- Rebuilt the channel editor, preset controls, output preview, batch panel and settings. Kept the existing preset and settings formats, image processing and export paths.
- Added an Atlas workspace for individual images and suffix-based material sets. Related maps share one layout with edge padding, missing-map fills and optional uniform downscaling.
- Added full, occupied-area and tile previews, per-channel inspection, scale and usage indicators, and single-step list undo.
- Export reviewed RGBA8 PNG layers and a JSON manifest with pixel rectangles and bottom-left UV coordinates into a new directory. Added cancellation and a 384 MiB output-layer limit.
- The new UI uses fixed-width side panels. The old channel flash, animated zoom and completion checkmarks are absent.
