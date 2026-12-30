<p align="center"><img src="pictures/logo.png" width="112" alt="Landing's logo"></p>
<h1 align="center">Landing</h1>
<p align="center">A glass dock that takes the place of the Windows taskbar.<br>Free beta for Windows 11.</p>
<p align="center"><a href="https://github.com/Shahzad152/Landing/releases/latest/download/Landing-Setup.exe"><b>Download Landing</b></a> (1.6 MB)</p>

<p align="center"><a href="https://github.com/Shahzad152/Landing/releases/download/v4.0.0/Landing-Touchdown.mp4"><img src="pictures/film.jpg" alt="Landing's glass dock coming down over a runway at night, with the words Cleared to land"></a><br><a href="https://github.com/Shahzad152/Landing/releases/download/v4.0.0/Landing-Touchdown.mp4">Get the film</a> (33 seconds, with sound)</p>

![Five docks with system, music, volume, brightness and recent file widgets](pictures/docks.png)

## What it does

- **Your apps** with window previews, plus its own Start and search.
- **50 widgets:** music, weather, calendar, system load, battery, Wi-Fi, Bluetooth, volume, brightness, clipboard, recent files and more. Most have several looks to choose from.
- **Live Island:** a small pill for downloads, charging, and camera or microphone in use.
- **Yours to arrange:** drag things on the dock itself, pick a ready style, or save your own. Bottom, top, left or right of the screen.
- **Built in Rust, open source:** all of its code is here.
- **Light:** a 3.5 MB app, about 110 MB of memory on the maker's PC.

![The Styles and Widgets pages in Settings](pictures/settings.png)

## Install

1. Download and open `Landing-Setup.exe`. It installs for you only, so it needs no admin rights.
2. Windows may say **"Windows protected your PC"**, because this beta is not signed yet. If you trust it, press **More info**, then **Run anyway**.
3. Landing hides the Windows taskbar while it runs, and starts with Windows. You can turn both off in **Settings > Windows**.

To check your download, run `Get-FileHash Landing-Setup.exe` in PowerShell. For 4.0.0 it should give:

```
fa379d1250b7925420d88fdc698a6819daab31066242308cfa19129ad6690070
```

**Taskbar missing?** Open Start and run **Landing - show the Windows taskbar**.

**Remove it:** Windows Settings > Apps > Landing > Uninstall. Your Landing settings stay in `%APPDATA%\Nimbus Dock` (its old name). Delete that folder too if you don't want them.

## Know before you try

- This is a beta. So far it has run on **one PC**: an ASUS laptop with Windows 11.
- Not tried yet: Windows 10, and more than one screen.
- Operating mode, keyboard light and some temperatures need an ASUS laptop.
- It does not update itself. Look here for new versions.

## Privacy

Landing has no account, no ads and no tracking. It goes online only for these:

| For | It asks |
|---|---|
| Weather and air quality | open-meteo.com. If you set no city, ipwho.is guesses it from your internet address |
| Money in search | open.er-api.com |
| Wallpapers | wallhaven.cc |
| Calendars you add by link | the link you gave |
| Web search | Google, in your own browser |
| Saving media, only if you use it | YouTube or Pinterest, and GitHub for yt-dlp and FFmpeg |

Save only media you have the right to save.

## Build it yourself

You need Windows and Rust's GNU tools ([rustup.rs](https://rustup.rs)). It was made with Rust 1.101; Microsoft's (MSVC) tools are not supported.

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu
cd rust
cargo +stable-x86_64-pc-windows-gnu build --release
```

The app is then `rust\target\release\landing.exe`. For the installer too, add [NSIS 3](https://nsis.sourceforge.io) and run `rust\installer\build.ps1` (it uses your default Rust, so make the GNU one the default first: `rustup default stable-x86_64-pc-windows-gnu`).

| Folder | What is in it |
|---|---|
| `rust/dock` | the app |
| `rust/vendor` | three small crates from Smooth, for glass, motion and shapes |
| `rust/installer` | the installer |

The code still says "Nimbus" in places: that was Landing's first name.

## Found a problem?

[Open an issue](https://github.com/Shahzad152/Landing/issues). Say what you did, what happened, your Windows version and your PC model. Please hide private things in screenshots.

## Support Landing

Landing is free. If you like it and want to help, you can send any amount:

- **PayPal:** `shadkhan7617835106@gmail.com`
- **UPI (India):** `shadkhan7617835106@oksbi`

## Licence

© 2026 Shahzad152. Landing is free software under the [GNU GPL, version 3](LICENSE): you may use, change and share it, and if you share your own version, its code must be open under the same licence. It comes with no warranty.

The open source parts it is built with keep their own licences: see [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).

Not made by or linked to Microsoft, ASUS or the makers of any app shown here. Names and logos belong to their owners.
