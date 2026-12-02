## Prepared Playlists and Calendar

In playlist mode a channel keeps a library of prepared playlists, and a
calendar puts them on air. Playlists can be prepared days or weeks ahead;
they start and end on their own.

Open **Player** in the web frontend. It has two tabs:

- **Playlists** is the library. Create playlists, fill them with files, web
  pages and live inputs, and save them.
- **Calendar** shows what is on air now, what follows, and a week or month
  view of everything that is scheduled.

### What is on air

Before every clip the playout asks the calendar:

1. A **calendar entry** that covers the current time puts its playlist on air.
2. Otherwise the **default playlist** plays. It always loops.
3. Without a default playlist the **filler** plays.

Where entries overlap, the one that **started last** is on air. A long entry
(a campaign until Christmas) can therefore carry a short one (a special on
Saturday afternoon); when the short one ends, the long one continues.

### Playlists

A playlist has a name, a colour for the calendar, and one of two behaviours
at its end:

- **Loops**: it starts over for as long as it is on air.
- **Plays once**: it plays through once. When it is through, the calendar is
  asked again, which normally brings the default playlist back before the
  entry ends.

One playlist of a channel can be the **default** (the star in the list). The
default fills every time nothing is scheduled, so it always loops and cannot
be scheduled itself; making a playlist the default removes its calendar
entries after a confirmation. An empty default counts as none: the filler
plays.

Name, colour and repetition are changed in the header of the editor and apply
at once. Saving the clips of a playlist that is on air does not interrupt it:
the clip that is playing finishes, and the stored clips follow.

### Clips

The clip dialog offers what the kind of source uses on air:

- **Files**: in and out point, the file length for reference, a separate
  audio file, graphics and splitting into parts.
- **Web pages** and **live stream addresses**: only the time on air; live
  streams start where they are live.
- **Live inputs**: the time reserved for the input; graphics and a separate
  audio file are not applied to a live input.

**Generate** fills the playlist from folders or from a template. Without a
total length every file of the chosen folders plays once; with one, the files
repeat until it is filled. A prepared playlist is not bound to a day, so the
generator never pads with filler. The generated clips go to the end of the
playlist or replace it.

### Calendar entries

An entry puts one playlist on air from a start until an end.

- **Start**: now, or a date and time.
- **End**: a date and time. For a playlist without an end, make it the
  default instead.
- **Repeat**: once, every day, or on chosen weekdays, optionally until a last
  day. A repetition keeps its length, so an entry from Saturday 00:00 until
  Monday 00:00 that repeats on Saturdays covers every weekend.
- **When the time comes**:
  - *Switch at the exact time*: the clip on air is cut when the entry starts,
    and the playlist is cut when the entry ends.
  - *Wait for the video on air to finish*: no clip is cut; the change happens
    at the end of the clip that is playing.

All times are wall-clock times of the **channel timezone**: 14:00 is 14:00 for
the channel, whatever timezone the browser is in. The timezone is shown on the
channel cards, under the player clock, in the calendar and in the log view, and
the interface says so when the channel clock differs from the browser. New
channels and the first channel of a new installation start with the timezone
of the browser.

Changes take effect right away. An entry that starts now, or the removal of
the entry on air, changes the programme within a second (or at the end of the
clip, for entries that wait).

### Where a playlist continues

- A calendar entry starts its playlist at the **first clip**.
- The default playlist continues **after the clip it was interrupted in**, so
  all of its clips get their turn.
- A playout that is (re)started, resumed after a pause or returns from a live
  input joins a scheduled playlist at the position it would have reached had
  it played since the start of the entry.

### Channels that used daily playlists

The first time a channel runs with the calendar, the playlist it played before
(the file of the current day, or the most recent one in infinite mode) is
stored as a looped playlist and made the default. The programme of the channel
therefore stays as it was. The daily files stay on disk untouched.

A channel whose **playlists** path is a single `.json` file or a remote address
is a fixed setup: it keeps playing exactly that, without library and calendar.

### Programme

`GET /api/program/{channel}` lists the clips the calendar puts on air in a time
span, following the playout as described above. The position of the default
playlist before the span is not stored, so the listing starts it at its first
clip. Entries that wait for the clip on air are shown at their set times.

### API

See the playlist library and calendar routes in the API documentation:
`/api/library/{channel}` for playlists and `/api/schedule/{channel}` for
calendar entries. `/api/schedule/{channel}/timeline?from=…&to=…` resolves
repetitions and overlaps into what is on air in a time span.

Prepared playlists and calendar entries are not part of
`--dump-config`/`--import-config`.
