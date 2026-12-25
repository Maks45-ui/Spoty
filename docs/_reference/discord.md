---
title: Discord presence
description: Local IPC and bounded playback metadata.
---

Spoty uses Discord Application ID `1585936027179294732`.
It sends `SET_ACTIVITY` with Listening type, the confirmed playing track's
title, artist, album artwork URL, playback timestamps, and a Spotify link.
Paused, loading and remembered session items clear the activity. Local paths
are never used for artwork or buttons. Discord receives only Spotify CDN
artwork URLs without query parameters, never audio or account credentials.

The desktop Discord client must be running and activity sharing enabled.
There is no Discord login, OAuth token, SDK, additional process, or new crate.
The existing backend runtime owns an asynchronous IPC connection. One watch
slot retains the latest snapshot. Track changes and seeks are coalesced to
at most one update every five seconds; clearing is immediate after the next
one-second playback sample. Timestamp drift within two seconds is ignored.
Discord restarts trigger reconnection while a track is playing, with a
15-second retry delay. Idle playback does no connection discovery. Quitting
closes the IPC connection; hiding to the tray keeps presence working.

Offline demos and tests never contact Discord. Protocol tests use in-memory
duplex streams, covering the handshake, activity, pause, heartbeat, replay
after reconnect, timestamps, untrusted artwork paths, and frame bounds.

Protocol: [Discord RPC over IPC](https://docs.discord.com/developers/topics/rpc).
