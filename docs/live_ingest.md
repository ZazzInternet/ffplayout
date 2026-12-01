### Live Ingest

With live ingest, you can switch from playlist or folder mode to an incoming live stream.

Live inputs are managed in **Media → Live inputs**, next to files and web
pages. Each live input is an RTMP or SRT listener with a link of its own; the
list shows the link a publisher sends to, its validity and how it goes on air.
For example, an RTMP listen address is:

```
rtmp://0.0.0.0:1936/live/my-secret-streaming-key
```

An SRT listener can use `srt://0.0.0.0:9000`. A sender may publish an MPEG-TS
stream to `srt://YOUR_SERVER:9000?mode=caller`. Configure FFmpeg input options
as key/value pairs on the listener, not in the URL. For encrypted SRT, set
`passphrase` (10–64 bytes) and `pbkeylen` (16, 24, or 32) on both sender and
listener. Listener mode and timeouts remain managed by ffplayout. Passphrases
are stored and returned unchanged through the authenticated configuration API;
restrict configuration access accordingly. Do not expose an unauthenticated SRT
listener directly to an untrusted network; bind it to a trusted interface or
restrict access with a firewall.

Demuxer options are a separate key/value map. By default FFmpeg detects the
input format. On an RTMP listener, `format=live_flv` explicitly uses FFmpeg's
live FLV demuxer; it is not enabled automatically. Other FLV demuxer options
can be set in the same map. For MPEG-TS-specific options on an SRT listener,
set `format=mpegts` as well (for example, `scan_all_pmts=1`). Generic input
probing options such as `probesize` and `analyzeduration` are also supported.
Reducing probing can prevent delayed tracks from being detected.

Ingest mode **can't** pull from a server: it listens for incoming publishers.
Up to 64 live inputs may be stored per channel, of which 16 can be enabled.
Enabled listeners inside their validity window run at the same time, and each listener of the same protocol needs a distinct
port. Priorities range from 0 to 100. When sources become ready together,
higher priority wins, followed by the stable listener ID. In automatic mode an active takeover is
not pre-empted by another listener. Changes are applied when the configuration is saved,
without restarting the channel playout or its outputs. Names, automatic takeover,
idle timeouts and the ingest log level update live. Priority changes affect the next
source selection and never pre-empt the source already on air.

Enabling or adding an input starts its listener; disabling or removing it stops that
listener. URL, port, protocol, protocol options and demuxer options reopen only the
changed listener. If that listener was on air, playback returns to the playlist at
the current scheduled time. Other listeners and outputs continue running. The
publisher may need to reconnect after a transport change. An unchanged connected
standby input keeps its connection. With no enabled listeners, the relay sleeps
until settings change.

#### Links

**New link** in the editor of a live input asks the server for a listener
address on a port that no live input of any channel uses, protected by a random
24-character key: the stream key of an RTMP link, or the `passphrase` of an SRT
link. Give every transmission its own live input, and with it its own link.
Generating a new link for an existing live input replaces the old one when the
live input is saved. The address is requested with
`GET /api/ingest/{channel_id}/link?backend=rtmp` (or `srt`).

A listener on `0.0.0.0` accepts publishers on every address of the server; the
panel then shows the link with the host name the panel itself was opened with.

#### Validity

A live input can have an opening and a closing time (`valid_from` and
`valid_until`, RFC 3339 timestamps in UTC; the panel edits them in the timezone
of the channel). Outside this window its listener is closed: a publisher cannot
connect before the opening time, and at the closing time the listener closes,
which also ends a running transmission and returns the program to the playlist.
An empty time means no limit on that side.

`POST /api/control/{channel_id}/ingest/extend` with
`{"listener_id": 1, "minutes": 15}` moves the closing time later. An expired
link is extended from the current time. The player page and the list of live
inputs have buttons for this.

#### Live inputs in a playlist

A playlist entry with the source `ingest://<id>` shows a live input for the
slot of that entry. Drag a live input from the media list of the player into
the playlist, as with a file; the slot is as long as the validity window, or
one hour without one, and can be edited.

```json
{
    "in": 0,
    "out": 3600,
    "duration": 3600,
    "title": "Sunday service",
    "source": "ingest://3"
}
```

Each live input chooses how it goes on air:

- **In the playlist** (`auto_takeover` off): the transmission goes on air only
  during its playlist entry. A publisher may connect earlier and waits on
  standby. Until its picture arrives, and after it stops, the entry shows the
  filler, or black without one, so the schedule keeps its timing. At the end of
  the slot the program continues with the next entry.
- **As soon as it connects** (`auto_takeover` on): the transmission interrupts
  the playlist whenever it arrives, as described below. A playlist entry for
  such a live input only reserves time for it.

Extending a live input also lengthens the playlist slot that shows it at that
moment. The playlist then continues with the entry scheduled for the time the
extended slot ends.

A playlist entry names its live input by id. A live input that is deleted and
created again gets a new id, so entries that named the old one only show the
filler: the playlist marks them with a warning, the player shows **Live input
not found** while such an entry runs, and the log says so. Add the live input
to the playlist again. The log also tells when an entry waits for its publisher,
when its live input is disabled or outside its validity, and when the entry puts
it on air.

While a live input is on air, the preview in the player has a red frame and a
**LIVE** badge with the name of the input. The badge also tells whether the input
plays for its playlist entry or in place of the playlist. A live input that takes
over by itself and stays on air past the end of its entry plays in place of the
playlist from then on.

#### Manual live takeover

In the editor of a live input, **Going on air** selects between the playlist and an automatic takeover. A live input set to **In the playlist** stays on standby outside its playlist entries until it is selected manually. Saving this policy does not require a channel restart and does not interrupt a source already on air. Listener policies are stored per row in `config_live_input.auto_takeover`. Listener IDs remain stable across configuration updates.

The player page shows a small button for each enabled, manually controlled input next to
the control-lock button. Unlock the controls first. **No signal** is disabled;
**Go live** selects a ready source; **End live** returns to the playlist at the
current scheduled time. Selecting another ready input switches sources without
restarting the outputs. The publisher can remain connected after **End live**.
After a disconnect/idle timeout the playlist resumes. A reconnected publisher on a manual input
needs another manual takeover; it does not automatically return on air. Automatic inputs retain priority-based selection whenever no source is selected. A manual selection can explicitly replace the current source.

Standby sources are continuously drained with bounded buffers. Readiness requires
decoded video, rather than just an accepted connection. Existing decode/input
work continues for connected standby publishers; no extra preview encoder is
created. The existing authenticated playout status stream carries readiness,
session tokens and selection state. There is no additional polling connection.
The status includes every enabled input, even without a publisher, so names and
button availability update in other open player pages too. When playout is stopped,
the stream sends `{"running": false, "ingest_inputs": [...]}` with no ready or
selected input instead of the former plain `not running` message.

Authenticated users with playout-control permissions can send
`PUT /api/control/{channel_id}/ingest` with
`{"listener_id": 1, "session": "<token from ingest_inputs>", "active": true}`.
Set `active` to `false` to end that selection. The command is idempotent, requires manual mode for that input, and
rejects tokens belonging to a previous connection. The public player has no
ingest controls.

When an accepted incoming stream produces video, ffplayout switches the program
output to that live source. The playlist clock continues in the background; the
player marks the currently scheduled clip and counts down its remaining time,
including subsequent entries. Ending live returns to the current scheduled
position. The output remains continuous.

In rare cases, it may happen that, for a short moment after switching, the image freezes, but then it will continue. Also, a brief frame flicker might occur.

#### Live idle timeout

Each RTMP/SRT listener has a **Live idle timeout (seconds)** field in the
frontend. The default is **2 seconds**; existing listeners receive that value
when the database migration runs. The API stores positive integer milliseconds
as `idle_timeout_ms`.

After saving with the normal configuration **Save** button, the new timeout takes
effect immediately without restarting playout or reopening its connection.
Both the listener watchdog and the return to playlist
playback read the same atomic value. The watchdog checks approximately every
100 ms; playlist fallback checks after each iteration with a 10 ms sleep,
subject to frame-processing time. Reducing the timeout can end a connection on
the next check if its current media gap already exceeds the new limit.

The initial wait for decodable frames remains ten seconds. Longer idle timeouts
tolerate longer delivery pauses but also delay recovery when a connected
publisher stops sending. Changes to URL or protocol reopen only that listener; they do not restart playout.

#### Delayed tracks and resource limits

For opt-in RTMP tests that measure resident memory across continuous streaming,
publisher reconnects and watchdog restarts, see [Live-input memory tests](live_memory_tests.md).

Live takeover starts with the first decoded video frame. Until then, the playlist
continues and incoming audio is kept in a rolling buffer of at most ten seconds
and 512 decoded frames. Older audio is discarded when either limit is reached;
late video can still trigger takeover without a publisher reconnect.

If an announced audio track is missing or temporarily stops delivering frames,
video can lead audio by up to 2.5 seconds before silence is generated. This grace
period prevents normal transport queueing and millisecond timestamp rounding from
being mistaken for an audio dropout. Late audio is aligned using its timestamps:
samples already replaced by silence are discarded, and partially overlapping
frames are trimmed rather than shifted. Sources without an audio track receive
silence immediately.

If a publisher announces an audio track but sends no audio packets at all during
startup, FFmpeg may wait for the first audio packet while probing the input. Live
takeover then starts only after probing has completed. Normal publishers such as
OBS continuously send audio packets containing digital silence when their audio
input is muted, so this delay should only affect unusual or malformed streams.

At most two readers may exist for the same channel and input URL, including old
readers that have not yet responded to cancellation. If both remain blocked, new
connections wait while playlist playback remains available. While blocked, this
condition is logged as an error at most once every five minutes per input,
including across listener restarts. Recovery is logged when a slot becomes
available. A permanently stuck reader may require restarting the ffplayout
process; restarting only the channel cannot forcibly terminate its thread.
