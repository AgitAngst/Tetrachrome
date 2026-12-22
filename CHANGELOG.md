# Changelog

## 0.3.0

- Migrated the Windows application from eframe to anvil-gpui 0.2.0. Pinned Rust 1.100.1 and switched to the UI-independent updater.
- Rebuilt the channel editor, preset controls, output preview, batch panel and settings. Kept the existing preset and settings formats, image processing and export paths.
- Added an Atlas workspace for individual images and suffix-based material sets. Related maps share one layout with edge padding, missing-map fills and optional uniform downscaling.
- Added full, occupied-area and tile previews, per-channel inspection, scale and usage indicators, and single-step list undo.
- Export reviewed RGBA8 PNG layers and a JSON manifest with pixel rectangles and bottom-left UV coordinates into a new directory. Added cancellation and a 384 MiB output-layer limit.
- The new UI uses fixed-width side panels. The old channel flash, animated zoom and completion checkmarks are absent.
