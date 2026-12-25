# Wave startup

`src/ui/startup.rs` draws seven rounded rectangles and existing font glyphs.
There are no texture uploads, video files, extra image caches or dependencies.
The context stores a finite intro state of at most 32 bytes. Geometry is transient.

The introduction runs once per main-window context for 1.15 seconds. Esc and
Skip finish it immediately. System reduced motion and economical glass effects
skip it entirely. Ordinary offline demos and existing UI tests skip the intro;
the explicit `startup-wave` demo surface enables visual inspection.

Backend events, authentication and Soloist startup continue in the existing
background frame. After the introduction the UI routes through the existing
SoloistView state machine. Loading uses actual Soloist status and the verified
device ID. It has no timer-based completion or simulated percentages. Download
progress is shown only for a known nonzero total. The existing loading grace
period still reveals the library, where recovery and errors use the existing
banner. Setup forms, key errors and sign-in errors remain accessible.

The intro schedules up to 60 frames per second while focused. The loading mark
schedules up to 30, or 8 while unfocused, and requests no animation frames when
reduced motion is selected or the status is ready. Minimized windows request no
animation frames. Actual frame rate remains controlled by the existing renderer.

For repeatable offline captures use `startup-wave`, `wave-loading` or
`wave-verifying`. These flags are absent from production builds. Unit tests
cover completion, skipping, reduced motion, no replay after sleep and readiness
requiring a verified device.
