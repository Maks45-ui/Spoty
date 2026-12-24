# Glass rendering

The native egui/OpenGL renderer draws the shared material in `src/ui/glass.rs`.
Navigation, side panels, recommendation cards, the playback bar and the compact
player use this material. Existing page actions and backend integrations remain
owned by their original modules.

## Optical surface

Six rounded rings with 48 vertices each displace backdrop texture coordinates
along the bevel normal. A second mesh produces directional rim reflections from
the pointer position. The material samples the existing wallpaper texture. It
does not sample rendered text or other foreground controls.

Without a photo, the material uses the album-derived atmospheric palette. The
palette fades over 550 ms. Pressed controls and sidebar visibility use a damped
spring with bounded integration steps. Page transitions fade their live contents
without storing page screenshots. System reduced motion disables these changes.

## Resource use

There are no new dependencies, framebuffer readbacks or per-panel textures.
The Rustify adaptation reuses `lyrics_backdrop` for a single blurred album
texture bounded to 256 by 256 pixels. Its existing worker decodes and blurs
off the UI thread. Custom wallpaper has priority. Economy mode skips this
request. The fullscreen view shares the same cache. Wallpaper blur continues to use the existing
640-pixel preview and asynchronous worker. Original wallpaper decoding remains
bounded by the existing image loader. Image and artwork caches retain their
existing limits.

A full optical surface uses 576 vertices before egui tessellation, including the
reflection mesh. Geometry is transient. The shared scene stores texture IDs and
colour values, without owning duplicate image buffers. Only visible cards draw
the material. The spring stops requesting frames after settling.

The economical effects option removes the refraction and reflection meshes and
uses opaque readable surfaces. It preserves navigation, playback, collection,
queue and customization actions. Users can change this option in appearance
settings. Existing photo and panel opacity values remain in the same settings.

Frame rate depends on window size, display scaling, driver, artwork and enabled
visualizers. A fixed 60 FPS guarantee requires measurements on each supported
hardware configuration.

## Validation

The optical mesh test covers narrow controls, tall panels and wide playback bars
in both themes, checking finite coordinates, valid indices and bounded geometry.
The demo surfaces `glass-photo` and `glass-economy` provide repeatable visual
checks without a Spotify session or music playback. Use the existing `light`,
`compact-player` and `lyrics-fullscreen` demo surfaces for the other layouts.

## Rustify adaptation

Rustify's MIT-licensed `ui_kit.rs`, `shell.rs`, `sidebar.rs` and home layout
provide palette values, 26-point panel corners, 12-point gutters, navigation
hierarchy and compact tile presentation. See THIRD_PARTY_NOTICES.md. The
original Rustify source archive stays outside the Spoty repository. Rust-glass
and its wgpu renderer are not added as dependencies. The existing Inter font
remains. User palettes, wallpaper, opacity and playback actions are preserved.
