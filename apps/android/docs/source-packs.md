# Writing a music source for Alpaca

Alpaca plays the files on the phone. Anything else, such as a streaming service or a
server on the listener's network, is a **source**: a separate Android app that Alpaca
binds and drives over AIDL. The code calls a source a pack (`PackDescriptor`,
`PackServiceBase`). This page describes what a source has to implement.

- Alpaca finds sources by querying Android for apps that answer a bind action. There is
  no registration, no list of approved authors and no key to request.
- Every installed app that answers the action is its own source, with its own row in
  Preferences and its own entry in Media Library. A queue can mix rows from several
  sources and from the phone.
- Two sources for the same service work side by side when they have different application
  ids.
- When a source is uninstalled, its rows stay in the playlist and are marked as missing.

## What a source is

| Part | Required | Purpose |
|---|---|---|
| A bound service answering `nl.mattix.andamp.source.BIND` | yes | The contract: playback, the library, the account and the audio |
| An activity answering `nl.mattix.andamp.source.SETTINGS` | no | Your own settings screen, opened from Alpaca's Preferences. The place to sign in, if the source has an account |
| An `update.json` on the web | no | Lets Alpaca tell the listener that a newer version exists |

Both components must be `exported`, because another app binds and starts them. They run in
your app's process. Alpaca loads none of your code.

```xml
<service
    android:name=".PackService"
    android:exported="true">
    <intent-filter>
        <action android:name="nl.mattix.andamp.source.BIND" />
    </intent-filter>
</service>

<activity
    android:name=".SettingsActivity"
    android:exported="true">
    <intent-filter>
        <action android:name="nl.mattix.andamp.source.SETTINGS" />
        <category android:name="android.intent.category.DEFAULT" />
    </intent-filter>
</activity>
```

### Permissions

A source that reaches a network declares `android.permission.INTERNET` in its own
manifest. `source-common` depends on `nl.mattix.andamp:network`, whose manifest adds
`ACCESS_NETWORK_STATE`, so a source built on `source-common` ends up with both. A source
needs no foreground service and no notification permission; see
[What Alpaca does](#what-alpaca-does).

### The launcher icon

Put the `MAIN`/`LAUNCHER` filter on an `<activity-alias>` that targets your settings
activity and is declared `android:enabled="false"`. Enable the alias from code.

The reason is an Android rule. From Android 10 on, when an app requests any permission and
its manifest declares a launcher activity as enabled, disabling that activity at run time
does not remove the icon: launchers show an icon that opens the app's system info page
instead. An alias that the manifest declares disabled can be turned on and off freely.

`PackLauncherEntry` in `source-common` does this. `PackServiceBase` calls its `restore()`
in `onCreate` with the alias name you give in `launcherAlias`. The icon is shown unless
the listener hid it, and the choice is kept in the source's own preferences.

### The mark in lists

Where the listener has more than one source, Alpaca marks each row of the library and, if they
ask, of the playlist with the source it comes from. A source can give its mark in two forms,
both named in meta-data on its service, so neither is part of the contract version:

| Meta-data | Points to | Used in |
|---|---|---|
| `nl.mattix.andamp.source.MARK` | a monochrome drawable, best a vector | the outline font, drawn as tall as the letters in the row's color |
| `nl.mattix.andamp.source.MARK_PIXELS` | a string array of up to nine rows of up to nine characters, `#` for ink and `.` for none | the skin's pixel font, one pixel to the skin's pixel, centered on the letters |

```xml
<service
    android:name=".PackService"
    android:exported="true">
    <intent-filter>
        <action android:name="nl.mattix.andamp.source.BIND" />
    </intent-filter>
    <meta-data
        android:name="nl.mattix.andamp.source.MARK"
        android:resource="@drawable/ic_launcher_monochrome" />
    <meta-data
        android:name="nl.mattix.andamp.source.MARK_PIXELS"
        android:resource="@array/alpaca_mark_pixels" />
</service>
```

```xml
<string-array name="alpaca_mark_pixels">
    <item>.###.</item>
    <item>#...#</item>
    <item>#.#.#</item>
    <item>#...#</item>
    <item>.###.</item>
</string-array>
```

The skin's letters are five pixels tall. Art of five rows sits level with them; a logo that
needs more room to be recognized can take up to nine, and stands out two pixels above and below.

Both are optional. Without the drawable, Alpaca takes the monochrome layer of the launcher
icon (Android 13 and up), or else the shape of its foreground layer. Without the pixel art, it
makes pixel art from whichever picture it took. A picture that is too full or too empty to
tell apart at that size is left out, and the first letter of the source's name stands in.
Alpaca reads all of this from the installed app, without binding it, and reads it again when
the app is updated.

### Application id and signing key

Pick an application id that no other app uses, and keep it. Two apps with the same id
cannot be installed together, so a fork that keeps the original's id cannot be installed
beside it. Sign with your own key and keep the key: Android only installs an update that
carries the same signature as the installed version.

## The contract

The contract is one AIDL interface (`IMusicSourcePack`), one callback interface
(`IPackListener`) and the parcelable types in `Wire.kt`. It is published on Maven Central:

```kotlin
implementation("nl.mattix.andamp:source-api:0.2.0")     // the contract (:core:packapi)
implementation("nl.mattix.andamp:source-common:0.2.0")  // the service side shared by every source (:pack:common)
```

Most sources depend on `source-common` and extend `PackServiceBase`. You can also copy the
`aidl` directory and the classes in `Wire.kt` into your project and implement the service
yourself. In that case:

- The package must stay `nl.mattix.alpaca.core.packapi`, because it is part of the
  interface descriptor that both ends compare.
- A copied parcel must have the same fields in the same order as `Wire.kt`. Parcels are
  read by position.

With the repository checked out, `./gradlew apiDocs` renders the KDoc of the contract and
of the player's side into `build/api-docs`.

```
IMusicSourcePack
  int apiVersion()                     the contract version; 2 today (PackApi.PACK_API)
  PackDescriptor describe()            who you are and what you can do
  PackAccount account()                whether this phone holds an account
  void listen(IPackListener)           register for state and account changes
  oneway setQueue/play/pause/stop/…    the transport
  PackAnswer ask(PackQuestion)         the library, one page at a time
  ParcelFileDescriptor openAudio()     the decoded audio, as a pipe

IPackListener (oneway)
  void onState(PackState)              playback state, whenever it changes
  void onAccount(PackAccount)          somebody signed in or out
```

### Versions

Alpaca calls `apiVersion()` first. If the number differs from its own `PACK_API`, it asks
nothing else of the source. For a lower number, Preferences show the source as too old for
this version of Alpaca, with a button that opens the page listing sources. For a higher
number, they show it as made for a newer version of Alpaca.

Parcels are positional and carry no field names. Adding, removing or reordering a field in
any parcel changes the bytes, so every such change needs a new `PACK_API`, and a source
and a player only work together when both are built against the same version. Enum values
cross as names (`PackState.transport`, `PackAlbum.kind`); a name the reader does not know
falls back to a default.

### Calls

The transport calls are `oneway`: they return at once, and the result arrives on
`IPackListener.onState`. `apiVersion`, `describe`, `account` and `ask` block until you
answer. They arrive on a binder thread in your process.

`PackServiceBase` runs every transport call on the main thread, in the order sent. `ask`
is answered on the binder thread and may block there.

### The queue

Alpaca sends rows with `setQueue` and `enqueue`. The source handles automatic advance,
shuffle and repeat within those rows and reports the cursor in `PackState`. During
shuffled playback, Alpaca sends `playAt` for manual skips so Next can pick another
row and Previous can follow listening history, including with older packs that
step through the queue in order. A skip while stopped only moves the cursor.

### Audio

`openAudio` returns the read end of a pipe. Write raw PCM into the other end: 44.1 kHz,
stereo, 16-bit, four bytes a frame, with no framing around it. That is the only format the
player renders (`PcmProvider.SAMPLE_RATE_HZ`, `CHANNELS`, `BYTES_PER_FRAME`).

On a seek, a change of track or a stop, close your end of the pipe. Everything already
written is discarded with it. Alpaca reads end-of-stream, flushes its own chain and calls
`openAudio` again for a pipe that starts at the new position. The stream has no markers
and no counters.

A write blocks while the player is not reading. That is the back-pressure that keeps the
decoder from running ahead of what is heard.

A source that plays its audio somewhere else, such as on another device, sets
`handsOverAudio = false`. Alpaca then does not call `openAudio`.

`PackAudioOut` in `source-common` implements the source's end of the pipe.

### The library

`ask` answers one page of one question (`PackQuestion.kind`: artists, albums, tracks,
playlists, playlist tracks, search, find artists, and the four of
[folders and genres](#folders-and-genres)). A page holds at most
`PackQuestion.PAGE` (500) items; set `PackAnswer.more` when there are more.

Return `PackAnswer(failed = true)` when you cannot answer, for example because the
connection is down. An answer with empty lists means there is nothing there, and Alpaca
shows it as an empty library.

### File Info

On demand the player can ask `PackQuestion.TRACK_INFO` (wire string
`trackInfo`) with the full track URI in `id`. This optional API 2 question
uses existing parcels. Return one matching `PackTrack` in `tracks`, including
an HTTPS `artworkUri` when available. Put additional text tags in
`playlists`, one `PackPlaylist(id = key, name = value)` per field. For this
question those entries are key-value pairs. No playlist operation runs.
Canonical fields include `artist`, `album`, `albumartist`, `year`, `date`,
`track`, `tracktotal`, `disc`, `disctotal`, `release_type`, `label`, `isrc`,
`barcode` and `copyright`. Use `album` for the release being played.
An optional `also_on` field lists other confirmed albums of that recording,
one title per line. Omit missing fields and keep the reply small.
The host treats this answer as read-only and ignores mismatched URIs.
A failed or unsupported question leaves the player showing its indexed
album, cover and queue data. The descriptor's PCM output format is
independent of the original encoded stream.

### Folders and genres

The library window's Lists tab has FOLDERS and GENRES. A source can add its folders and
genres to the phone's there. It says which of the two it gives in meta-data on its service, so they
are not part of the contract version:

```xml
<meta-data
    android:name="nl.mattix.andamp.source.FOLDERS"
    android:value="true" />
<meta-data
    android:name="nl.mattix.andamp.source.GENRES"
    android:value="true" />
```

Alpaca then asks four more kinds of question. It asks them of no other source, because a
source answers a kind it does not know as failed.

| `PackQuestion.kind` | `id` | Answer |
|---|---|---|
| `folders` | | the folders that hold tracks, in `playlists` |
| `folderTracks` | a folder's id | the tracks in that folder, not those in folders below it |
| `genres` | | the genres the tracks are tagged with, in `playlists` |
| `genreTracks` | a genre's id | the tracks tagged with that genre |

A folder or a genre crosses as a `PackPlaylist` with no owner: its id, its name and how many
tracks it holds (`UNKNOWN_COUNT` when you do not know). Name a folder by its path from the
folder above the top of the library, `Music/Artist/Album`, the way the phone's folders read.
Under All Sources, a folder or genre with the same name in several sources is one row, with
the tracks of each.

A source built on `BrowseSource` and `PackAnswers` implements `BrowseGroups` on its library.
A server that lists tracks with the paths of their files but no folders can group them with
`TrackFolders` in `source-common`. Alpaca keeps the lists of folders and genres between
launches and asks for them again in the background, so listing every folder may take a
while; the tracks of a folder or genre are asked for when it is opened.

### The account

Alpaca learns about the account in two ways, and a source implements both:

- It calls `account()` when it binds and whenever it needs to know again. Answer from what
  is stored on the phone, without contacting the server, because the call blocks.
- The source calls `IPackListener.onAccount` on every registered listener when somebody
  signs in or out on its settings screen. With `PackServiceBase`, the settings screen
  calls `PackServiceBase.signedIn(context, service)` or `signedOut(context, service)`,
  and the service tells the listeners.

## What Alpaca does

- It renders the source's audio through its own chain: the equalizer, balance, the effect
  rack, volume, and the tap the visualizers read. This is the same chain a file on the
  phone goes through.
- It draws the source's rows in the same playlist as the phone's music and plays a queue
  mixed from both.
- It holds the media session, the notification and the foreground service while anything
  plays.
- It binds the source with `BIND_INCLUDE_CAPABILITIES`, which keeps the source's process
  from being frozen while it decodes.

A source therefore needs no foreground service and no notification of its own.

## Identity

Alpaca binds whatever source the listener installed. It has no pinned key and no list of
approved authors.

The source's page in Preferences shows the app's label, its package name and the first
four bytes of the SHA-256 of its signing certificate. A source that was replaced by one
from a different author shows a different fingerprint. Android requires an update to be
signed with the same key as the installed version, so only the holder of your key can
publish an update to your source.

Your service answers any app that binds it. If your source holds something that another
app on the phone should not use, such as an account with a subscription, check the caller
yourself, for example by asking the listener once for each calling package. The Subsonic
and Jellyfin sources do not check the caller. Their credentials are not sent over the
contract.

## The descriptor

```kotlin
PackDescriptor(
    scheme = "example",        // your rows are example:track:…; also your source's id
    label = "Example",         // shown in menus and Preferences
    version = "1.0.0",         // your own version, in the form your update.json uses
    canSeek = true,
    canEditQueue = true,
    canSearch = true,
    hasPlaylists = true,
    hasCatalogue = true,
    skinnable = true,          // whether a skin may be chosen for your tracks
    updates = "https://…/update.json",
    home = "https://…",        // where a listener gets your source
    handsOverAudio = true,     // false for a source that plays somewhere else
)
```

Set the capability fields to what the source can do.

**`scheme`.** A row's address starts with the scheme, and the scheme routes the row to
your source: `example:track:123` goes to the source whose scheme is `example`. A phone
without that source shows the row as `[Missing source: Example]` and keeps it. Saved
playlists record the scheme, so do not change it between versions: rows saved under the
old scheme would no longer reach your source. The scheme may be written with or without a
trailing colon.

**`home`.** Alpaca writes `home` into a saved playlist beside the rows. A phone without
your source, or a person who was given the playlist, can then be sent to the page where
the source is available.

**First install.** Alpaca stores each source's scheme and label after it has reached the
source. On the first launch after installing, the source appears once the first binding
has completed. On later launches it is drawn from the stored values at once. A source that
never appears has not answered `describe()`.

## Updating and uninstalling

Publish an `update.json` and put its URL in `updates`:

```json
{ "version": "1.1.0", "page": "https://example.org/source/download" }
```

Alpaca's Preferences then tell the listener that a newer version exists and open `page` in
the browser. Alpaca does not download or install anything.

Test uninstalling your source. Alpaca must keep the rows, mark them as missing and go on
playing everything else.

## Publishing

A source is an ordinary Android app. You can hand out the APK from your own page, put it
on F-Droid or publish it on Google Play. The contract does not depend on how it is
installed.

## Sources to read

Three complete sources, each in its own repository. All connect to a server on the
listener's network and stream its files over HTTP.

- [andamp-source-subsonic](https://github.com/mattijsf/andamp-source-subsonic)
- [andamp-source-jellyfin](https://github.com/mattijsf/andamp-source-jellyfin)
- [andamp-source-plex](https://github.com/mattijsf/andamp-source-plex)

Read their `PackService`, which extends `PackServiceBase`, for the service side, and
`:backend:pack` in this repository for the player's side.

Playback for such a source is `StreamPlayback` in `source-common`. The source supplies a
`locate` function that returns a `StreamRequest` for a row: the URL, the headers to send
with it, and whether the response can be sought in.

Set `seekable` correctly:

- A file the server sends unchanged answers byte ranges. Leave `seekable = true`; the
  decoder seeks inside the open response.
- A stream the server transcodes while sending is a 200 response without ranges, and
  `MediaExtractor` cannot seek in it. Set `seekable = false`, and put the position
  `locate` is given into the request as the server's own offset (`timeOffset` for
  Subsonic, `StartTimeTicks` for Jellyfin, `offset` for Plex). A seek then opens the row
  again at the new position.

A transcode marked `seekable = true` keeps playing from where it was while the seek bar
shows the new position.

The other kind of source has a decoder of its own. It implements `PcmProvider` and hands
its samples to `PackAudioOut`.

[andamp-source-template](https://github.com/mattijsf/andamp-source-template) is the
smallest source that builds, and a starting point for a new one.
