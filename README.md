# NicoReader

*English · [Italiano](README.it.md)*

A reader for comics, manga and webtoons: a black gallery where only the page
exists. Pages are downscaled in linear light (screentones keep their tone, no
moiré), turn in a millisecond, and reopen where you left off.

It reads folders, CBZ/ZIP, CBR/RAR (solid archives too), CB7/7Z, CBT/TAR,
PDF and EPUB (the ones made of images: manga and comics), with JPEG, PNG, WebP, GIF, BMP, AVIF and JPEG XL pages. It has a library
organized by series (from ComicInfo.xml when a volume has one, so manga also
open right to left on their own) and tags (characters, authors, genres...
that you can also add while reading), thumbnails, bookmarks, two-page spreads, a vertical strip
for webtoons (detected automatically), zoom, a magnifier,
brightness/contrast/gamma, customizable keys, ten themes (from Black and
Paper to Sepia, Night and the high-contrast Signal), a larger or smaller interface,
a backdrop that takes on the page's color (all in Settings → Reading), and optional AI upscaling
(Real-ESRGAN, on the graphics card, nothing to download). The library can
also show the volumes of a Komga or Kavita server, read page by page
without downloading them. The interface is
in English and
Italian.

## Download

NicoReader is installed and updated from **NicoHub**, which keeps the Nico
apps in one place. NicoHub comes with no apps: from its list you install
NicoReader (and the apps still to come) with one click, and it appears among
your apps as an icon that opens it. Each app has its own version: when one is
out, NicoHub shows it and updates that app alone with one click, and it
updates itself the same way: it downloads the new version, installs it and
reopens. Where it can't replace itself (run from the Windows zip, or from a
folder it can't write to) the button downloads the installer into the
Downloads folder and opens it. The theme and the interface size you choose
there apply to every app.

The apps in NicoHub: **NicoReader**, for comics, manga and webtoons (this
README), and **NicoVideo**, the video player: MKV, MP4, WebM, AVI, MOV and
nearly everything else, with a trimmed-down FFmpeg (the decoders of VLC) and
rav1d for AV1. The graphics card decodes the video where it can (D3D11VA on Windows, VideoToolbox
on macOS, Vulkan on Linux; the processor otherwise, and if the card gives up
halfway), then converts and resizes the frames. The controls are the
usual ones: a click or Space plays and pauses, the arrows skip 5 seconds and
change the volume, F or a double click goes full screen, and a video opens
by dropping it on the window. Subtitles: those inside the file (text, and the
images of Blu-rays and DVDs) and the .srt, .ass and .vtt files next to the
video, or dropped on the window; V cycles through them and B through the
audio tracks, or pick them from the menu next to the volume.

| System | NicoHub |
|---|---|
| **Windows** (most PCs) | [NicoHub-windows-x64-setup.exe](https://github.com/nicgnello-cyber/NicoReader/releases/latest/download/NicoHub-windows-x64-setup.exe) |
| **Windows on ARM** (Snapdragon X, Surface Pro 11) | [NicoHub-windows-arm64-setup.exe](https://github.com/nicgnello-cyber/NicoReader/releases/latest/download/NicoHub-windows-arm64-setup.exe) |
| **macOS** 10.15 or later, Intel and Apple Silicon | [NicoHub-macos.dmg](https://github.com/nicgnello-cyber/NicoReader/releases/latest/download/NicoHub-macos.dmg) |
| **Linux**: any distribution, one file | [NicoHub-linux-x64.AppImage](https://github.com/nicgnello-cyber/NicoReader/releases/latest/download/NicoHub-linux-x64.AppImage) |
| **Linux**: other distributions | [NicoHub-linux-x64.tar.gz](https://github.com/nicgnello-cyber/NicoReader/releases/latest/download/NicoHub-linux-x64.tar.gz) |

To use it on Windows without installing anything:
[zip x64](https://github.com/nicgnello-cyber/NicoReader/releases/latest/download/NicoHub-windows-x64.zip),
[zip ARM64](https://github.com/nicgnello-cyber/NicoReader/releases/latest/download/NicoHub-windows-arm64.zip).
What changed in each version: [Releases](https://github.com/nicgnello-cyber/NicoReader/releases).

The apps go into a folder of their own (`%LOCALAPPDATA%\NicoHub\app` on
Windows, `~/Library/Application Support/NicoHub/app` on macOS,
`~/.local/share/NicoHub/app` on Linux), without administrator rights.
Uninstalling NicoHub removes them too; reading progress and settings stay.

Had NicoReader installed on its own (up to 0.7.1)? Install NicoHub, then
NicoReader from its list: the settings, the library and the reading progress
are the same. The old NicoReader can then be uninstalled.

## Installing

**Windows.** Run the `-setup.exe`. It isn't signed, so the first time Windows
SmartScreen shows a warning: click "More info", then "Run anyway". It
installs for the current user without asking for administrator rights (you
can choose "for all users" instead), with a Start menu entry and a desktop
icon if you want one. Uninstall it from Settings → Apps. To open CBZ, CBR,
CB7, CBT and PDF files with a double click: right click on one → Open with →
Choose another app → NicoReader (or "Choose an app on your PC" and
`%LOCALAPPDATA%\NicoHub\app\nicoreader\NicoReader.exe`).

**macOS.** Open the dmg and drag NicoHub into Applications. It isn't signed
with an Apple developer account, so macOS blocks it the first time: open it
from System Settings → Privacy & Security → "Open Anyway" (only once), or
from Terminal with `xattr -dr com.apple.quarantine /Applications/NicoHub.app`.
Once opened, NicoReader is among the apps of the Finder's "Open With" for
CBZ, CBR, CB7, CBT and PDF files, and opens the volumes dragged onto its icon
in the Dock.

**Linux.** The AppImage needs no installing: make it executable (`chmod +x
NicoHub-linux-x64.AppImage`, or Properties → Allow executing) and open it.
With the tar.gz: extract it wherever you like, then `./installa.sh` adds
NicoHub to the application menu (for the current user only, no sudo needed);
`./installa.sh --rimuovi` removes it again. The same `installa.sh`, in
NicoReader's folder (`~/.local/share/NicoHub/app/nicoreader/NicoReader`),
adds NicoReader to the menu and to the programs that open CBZ, CBR, CB7, CBT
and PDF files. You need Vulkan drivers (Mesa or NVIDIA's) and
libxkbcommon-x11, which every desktop already has.

The code also builds for Linux ARM64, but there are no packages for it yet.

## Using it

NicoReader always starts from the **Home** page: buttons for the library,
the tags, opening a file or a folder, adding a folder or a server to the
library, the settings; and below, "Continue reading" with the volumes you read
last. The little house at the top left (in the reader and in the library)
takes you back Home, and so does closing a volume or Esc from the library.
To reopen the last volume at launch instead, turn on "Reopen the last
volume at launch" in the settings.

Open a volume from Home, with Ctrl+O (Cmd+O on a Mac), from the library, or
by double-clicking the file. Ctrl+, opens the settings (keys included).
**Esc** (or the mouse's back button) goes back: from reading to the library,
from a series to the library, from the library to Home; it never closes the
app, which closes with **Ctrl+Q** (Cmd+Q on a Mac). On Windows the
volumes you read last are also in the jump list: right click the NicoReader
icon on the taskbar.

At the last page, going forward once more tells you which volume comes
next, and going forward again opens it; at the first page, going back twice
opens the previous one, at its last page. Which one depends on where you
opened it from: the next in the series (by number), in the reading list, or,
in the folder view, the next on disk, moving on to the next folder when one
is finished. Both are also in the right-click menu, under In the series.

On a touch screen, tap the sides to turn pages or swipe; drag to move a
zoomed page or to scroll the strip, the library and the thumbnails; pinch
with two fingers to zoom (in the strip it changes the width); double-tap the
middle to zoom in or back out; hold a finger down for the menu. On a Mac
trackpad, pinch to zoom.

If a file name is messy and the volume has no ComicInfo.xml, right-click it
in the library → Edit details… to set its title, series, number and reading
direction. The corrections live in `correzioni.json` in the data folder, so
the files stay untouched (server volumes too); "Back to the file's details"
in the same menu undoes them.

The tree icon in the library bar shows the library by folder, as on disk:
subfolders first (with the cover of the first volume inside), then the
volumes, in natural order (2 before 10), with the path at the top to go back
up (Backspace, Esc or the mouse's back button too). Folders full of different series, like an
author's, are also collections. NicoReader remembers the view and the last
folder you were in.

The lines icon next to it sorts the library: by name, recently added,
recently read, or by year (from ComicInfo.xml or the EPUB data). Two series
with the same name in different folders, like `Batman (2011)` and
`Batman (2016)`, stay separate.

Every volume has its tags: authors, characters, teams, genre, type (manga,
graphic novel...), language, places, publisher, collections, reading lists
and free labels. They come from ComicInfo.xml (Writer, Penciller,
Characters, Teams, Genre, Format, LanguageISO, Locations, Publisher,
SeriesGroup, StoryArc, Tags), from EPUB metadata and from a Komga or Kavita
server; and you can add them while reading: **E** (or right click → Volume
tags…, or from a cover's menu) opens the volume's tags. Pick the kind with
← →, type (the tags already in the library are suggested, with how many
volumes have them) and Enter adds it; the × removes it. The tags you add are
kept in `correzioni.json`, in the data folder: the volume's file is never
touched. If you move or rename it outside NicoReader (to another library
folder), the next scan recognizes it by its fingerprint (size, start and end
of the file, in `impronte.json`, taken as soon as you tag or open it): tags,
corrections, reading position and bookmarks follow it. A volume moved before
it had a fingerprint is recognized by its file name, if the library has only
one like it. A click on a tag takes you to the library, among the other volumes
that have it ("this character is also in..."). The shelves icon in the
library bar shows all the tags, by kind; and the search finds a volume by its
tags too, in every view: the matching tags sit in a row above the volumes
found. As you type ("acti"), from the first letter, a drop-down suggests
series, tags (Action..., with their kind) and volumes that match, with how
many volumes they have; a click, or ↓ and Enter, opens the series, takes you
to the tag's volumes or opens the volume. To search one kind only, put it in
front with a colon: `character:wolverine`, `genre:crime`, `author: moebius`
(`tag:` searches every kind). A reading list opens in its own order, even
across different series.

For a volume that belongs to a series, the tags panel has two choices at
the top, *This volume* and *The whole series* (Tab switches): on the series
a tag is added to, or removed from, all its volumes at once, and a tag only
some of them have says so ("3/12"). The same from the library: right click
on a series stack → Series tags…. In the list of tags, right click on a tag:
*Rename…* changes its name on every volume (if a tag with the new name
already exists, the two become one), *Remove from every volume…* asks first,
then removes it.

The search combines several conditions, which must all hold:
`character:wolverine author:"chris claremont" -tag:read` finds the volumes
with Wolverine, by Chris Claremont, that you haven't marked "read" yet.
Quotes keep several words together, and a tag's name must be exactly that;
a minus excludes. The drop-down completes the last condition among the
volumes that match the others.

To tag several volumes at once, even from different series: pick the first
with **Ctrl+click** (Cmd+click on macOS), with **Space** on the cover the
arrows highlight, or with right click → Select; then a plain click picks
the others. A click on a stack opens it, to pick among its volumes
(Ctrl+click picks it whole); the selection stays as you go in and out of
series. A bar at the bottom says how many, and *Tags…* opens the panel for
all of them; its cross drops the selection. In the panel, as you type, tags
of the other kinds are suggested too, with their kind beside them. Every tag
change (added, removed, renamed, removed from every volume) is undone with
**Ctrl+Z** (Cmd+Z), one after the other.

A search you use often can be saved: while searching, the bookmark in the
search field asks for a name, and the search shows up at the top of the tags
("Wolverine to read"); a click runs it again on the volumes of the moment.
A red bookmark means the typed search is already saved: another click
removes it (or right click on its cover among the tags).

Brightness, contrast and gamma (settings → Image) apply to every volume;
with a volume open, *For this volume only* keeps them for that one, for the
scans that are too light or too dark, and the others stay as they are.

To read from a Komga or Kavita server: in the library, the folder icon → Add
a server…. For Komga, the server address with your user
name and password; for Kavita, the OPDS link from your user settings (it
contains the key, so no password is needed). The server enters the library
only if it answers; its series and volumes appear next to the local ones,
and pages are fetched one at a time (OPDS page streaming), so a volume opens
right away. Typing in the library also searches the servers, after a short
pause: what the library doesn't have (a server too big to read whole, or a
match in a summary or a tag) appears below, under "On the server".

The reading position is shared with the server: read a chapter on your
phone with Komga's or Kavita's app and NicoReader picks up from there, and
the other way round. To read away from home, right click a volume →
Download to read offline: the library marks it "downloaded", and it opens
even when the server can't be reached (the library keeps showing the
server's volumes as they were last time). What you read offline reaches the
server the next time it answers.

On Windows and macOS the password goes to the system keychain (Credential
Manager, Keychain), not to the settings file; on Linux it stays in
`impostazioni.json`, readable only by you. Either way it is handed to curl
on its standard input, never on the command line.

A password-protected PDF asks for its password when you open it. On
Windows and macOS NicoReader keeps it in the system keychain and doesn't
ask again; on Linux it asks at each launch.

NicoReader itself never goes online for its updates: NicoHub looks for them
at each launch (it asks GitHub for its catalog of apps and for its own latest
version, nothing else is sent) and installs them, checking each download
against the SHA-256 written in the catalog. At the first launch of a new
version, NicoReader says so for a few seconds.

From the command line, after building it:

    rust\target\release\fumetto.exe [volume]      (Windows)
    rust/target/release/fumetto [volume]            (Linux, macOS)

## Building

In the `rust` folder, with Rust (rustup) and nasm (not needed on ARM64; on a
Mac you also need the Xcode command line tools, `xcode-select --install`):

    cargo build --release
    cargo test --workspace

Before a pull request, `cargo fmt --all` and
`cargo clippy --workspace --all-targets -- -D warnings`: GitHub Actions
checks both.

On Linux and macOS the PDF tests need pdfium in `vendor/pdfium/`:
`pacchetto.sh` and `pacchetto-mac.sh` download it the first time they run.
On Linux NicoVideo's sound needs the ALSA headers (`libasound2-dev`).
NicoVideo uses its own trimmed-down FFmpeg 9.1 (LGPL, shared libraries, 12 MB
instead of 80), loaded while it runs: `./ffmpeg.sh` builds it in
`vendor/ffmpeg/` for this system (`./ffmpeg.sh windows-x64` or
`windows-arm64` builds the Windows one from Linux), and NicoVideo's tests
that need it are skipped without it.

The packages to distribute, each app with its own version (NicoHub: the zip
and the installer for Windows, the AppImage and the tar.gz for Linux, the dmg
for macOS; NicoReader and NicoVideo: the zip, the tar.gz and the dmg that
NicoHub installs):

    powershell -ExecutionPolicy Bypass -File pacchetto.ps1               (Windows x64)
    powershell -ExecutionPolicy Bypass -File pacchetto.ps1 -Arch arm64   (Windows ARM64)
    ./pacchetto.sh                                                       (Linux)
    ./pacchetto-mac.sh                                                   (macOS)

Add `-App nicohub`, `-App nicoreader` or `-App nicovideo` (`nicohub`,
`nicoreader` or `nicovideo` with the two `.sh` scripts) for one app only. NicoHub's Windows installer needs Inno
Setup 6 (`winget install JRSoftware.InnoSetup`); without it, `pacchetto.ps1`
says so and builds only the zip.

GitHub Actions builds the same packages (`.github/workflows/pacchetti.yml`):
manually from Actions → Pacchetti → Run workflow (choosing the systems), for
every publishing tag, and for pull requests that touch the code.

### Publishing a version

Each app is published on its own, with its own tag:

| App | Version in | Tag |
|---|---|---|
| NicoHub | `rust/crates/nicohub/Cargo.toml` | `v0.7.3` |
| NicoReader | `rust/Cargo.toml` (the workspace's) | `nicoreader-v0.7.1` |
| NicoVideo | `rust/crates/nicovideo/Cargo.toml` | `nicovideo-v0.1.0` |

Raise the app's `version`, merge, then create its tag, either from the GitHub
website (Releases → Draft a new release → tag, create on publish → Publish
release) or with

    git tag nicoreader-v0.7.1
    git push origin nicoreader-v0.7.1

Actions builds that app's packages for every system (it stops if the tag
doesn't match the version).

- **NicoHub** (`v*`): it publishes them in the Release, under the
  version-less names the Download links use, with the notes from
  `.github/note-release.md` if the Release has none. It becomes the latest
  Release, and NicoHub already installed offers to update itself. To rewrite
  only the notes of the current version: Run workflow with "note" checked.
- **NicoReader** (`nicoreader-v*`) and **NicoVideo** (`nicovideo-v*`): the
  app's Release is turned into a pre-release (it never becomes the latest
  one: from GitHub you download only NicoHub), with the notes from
  `.github/note-app.md` if it has none. Then Actions writes the app's entry
  (version, files, sizes and SHA-256) into the
  catalog, `app.json` in the `catalogo` pre-release, created the first time;
  the other apps' entries stay as they are. NicoHub reads it at each launch
  and offers the update.

## License

NicoReader is licensed under either MIT or Apache-2.0, at your option
([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)). The libraries
it includes have their own licenses, collected in the `licenze` folder of
each package.

The program used to be called Fumetto: folders and modules in the code
(`rust/crates/fumetto`, ...) still carry that name, and the code comments and
the project notes are in Italian.

## Where the rest is

The project status, decisions, measurements and next steps are in
`LAVORO_E_PROSSIMI_PASSI.txt` (in Italian).
