# Changelog

All notable changes are documented here using Keep a Changelog and Semantic Versioning.

## Unreleased

## [2.0.0] - 2026-12-19

### Fixed

- **Breaking:** Align the application name with niri-tonic-viewers: invoke niri-tonic-viewers instead of niri-tonic-viewer, rename the XDG configuration directory accordingly and update desktop associations to io.github.tdesaules.NiriTonicViewers.desktop.

[2.0.0]: https://github.com/niri-tonic/niri-tonic-viewers/compare/1.0.0...2.0.0

## [1.0.0] - 2026-12-12

### Added

- Add an extensible two-pane document viewer
- Move file controls and title into the inspector
- Simplify the inspector and text selection menu
- Render extended Markdown and highlight code in Nord
- Frame code blocks with rounded Nord panels
- Style tables with rounded Nord rows
- Show source word and character counts
- Estimate source tokens in the inspector
- Frame inline code and math in prose and tables
- Style alerts, list markers and code typography
- Find and navigate text in the rendered document
- Map rendered ranges to the original source
- Add source view and document-wide selection
- Add Nord page controls, cyclic zoom and text interaction
- Show cached text statistics for the active page
- Fit pages to the reading width by default
- Decode common raster formats and camera RAW previews
- Share the floating zoom controls with the PDF view
- Render scalable SVG and decode HEIF and AVIF photos
- Expose release version and installed preview checks

### Fixed

- Simplify file details and soften selection focus
- Lay out table cells in a responsive grid
- Normalize vertical spacing between blocks
- Preserve vertical padding in table cells
- Measure tables at the reading width
- Avoid a blank line after quote cards before lists
- Align reading sections and shorten link hover delay
- Let readers drag the find dialog by its title
- Clear stale selections and open pointer menus neutrally
- Isolate transient highlights from label markup
- Wait for pointer movement before showing menu hover
- Align Markdown source with the top of the reader
- Avoid selecting text when toggling source
- Detect the raster format from its signature
- Restore native GTK link tooltip timing
- Check out the viewer using its native Git object format

[1.0.0]: https://github.com/niri-tonic/niri-tonic-viewers/releases/tag/1.0.0
