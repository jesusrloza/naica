# naica

[![Release](https://img.shields.io/github/v/release/jesusrloza/naica)](https://github.com/jesusrloza/naica/releases/latest)
[![CI](https://github.com/jesusrloza/naica/actions/workflows/ci.yml/badge.svg)](https://github.com/jesusrloza/naica/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/github/license/jesusrloza/naica)](LICENSE)
[![Written in Rust](https://img.shields.io/badge/Rust-2024_edition-b7410e?logo=rust)](Cargo.toml)
[![Linux](https://img.shields.io/badge/Linux-333?logo=linux&logoColor=white)](#install)
[![Windows](https://img.shields.io/badge/Windows-0078d4)](#install)
[![macOS](https://img.shields.io/badge/macOS-555?logo=apple&logoColor=white)](#install)

**476 small tools in one window, and none of them upload your files.** naica converts images, edits PDFs, cuts audio and
video, cleans text, formats JSON, does sums and creates passwords, all on your computer. One Rust app for Linux, Windows
and macOS, with no account and no telemetry.

![naica window: glass panels over a dark background with threads of light](assets/screenshot.png)

## Why naica

Joining two PDFs or shrinking a photo usually means giving the file to a website you know nothing about. naica does those
small jobs in a native window instead.

- **Private.** naica has no network code. It only saves your settings: language, colors and which categories are open.[^network]
- **Safe with your files.** Every result is a new file, and an existing name gets a number instead of being overwritten.
- **Quick to find.** Press `Ctrl+K` and type what you need, in English or Spanish. Or drop a file on the window and naica
  opens the right tool.
- **Yours to look at.** Light and dark, with several color themes, in English or Spanish.

[^network]: Two programs it can call may connect on their own: tectonic, if you use it for LaTeX, downloads the packages it
    needs, and your browser loads whatever a page you try asks for.

## What it does

| | |
|---|---|
| **Images** | Convert, edit, crop, compare, frame and combine pictures |
| **Design** | Colors, type, grids, CSS and SVG |
| **PDF** | Organize, edit, sign, redact, protect and create PDFs |
| **Audio and video** | Trim, convert, compress and record |
| **Text** | Clean, count, compare and extract |
| **Data** | JSON, CSV and SQL |
| **Code** | Format, encode, hash and test |
| **Web and network** | Links, requests and subnets |
| **Calculate** | Units, math, money, dates and more |
| **Security** | Passwords, keys, encryption and JWT |
| **Business** | QR codes, invoices and receipts |
| **Files and computer** | ZIP, duplicates and what is inside a file |

<details>
<summary><b>See all 69 groups</b></summary>

**Images**

| Group | Tools |
|---|---|
| **Convert and resize** | JPG, PNG and WebP, one or many. It also opens HEIC, AVIF, GIF, BMP and TIFF |
| **Edit images** | Text, arrows, shapes, numbered steps, drawing, pixelate, frames, backgrounds and effects on a photo or screenshot, with undo |
| **Crop and turn** | Crop by dragging, straighten, mirror, tilt, circles, rounded corners and borders |
| **Effects** | Light and color, black and white, two tones, blur, sharpen, grain, sketch, print dots, pixel art, ASCII and others |
| **Cover and erase** | Cover or pixelate areas, watermarks, erase spots, remove plain backgrounds, green screens, extract a signature |
| **Join and split** | Join images, stitch screenshots, contact sheets, sprite sheets, split into parts |
| **View and compare** | Zoom, compare two images and highlight what changed, see colors with color blindness |
| **Frames and text** | Browser, window, phone and laptop frames, memes, captions, text on an image, code as an image |
| **Icons and GIF** | Favicons, ICO, app icons, GIF from images, frames of a GIF |
| **HEIC and AVIF** | To JPG, PNG or WebP |
| **Images for social media** | Posts, stories, headers and thumbnails at the size of each network, profile pictures |
| **Backgrounds** | Waves, blended colors, patterns and noise, in PNG or SVG, and placeholder images |
| **Metadata** | See camera, date and location, or remove them without losing quality |

**Design**

| Group | Tools |
|---|---|
| **Color and type** | Pick a color, also from the screen, and convert it, palettes, contrast, type scales, font pairs, inside a font |
| **Measures and grid** | Spacing scales, grid columns, golden ratio, `clamp()`, pixels to rem, vw and vh |
| **CSS generators** | Gradients, shadows, corners, glass, buttons, blobs, noise and patterns, with a preview |
| **SVG** | Make smaller, copy as code, inspect, to PNG |

**PDF**

| Group | Tools |
|---|---|
| **PDF pages** | Organize pages visually, merge, split, extract, delete, reorder, rotate, duplicate, reverse, odd or even, fronts and backs |
| **Edit PDF** | Write, draw, highlight and place images on the pages; join, reorder, turn, duplicate and remove pages, with undo |
| **View and export** | Read, present full screen, part of a page as an image, compare two PDFs, to JPG, PNG or WebP |
| **Text and images** | PDF to text or HTML, count words, extract images and attachments |
| **Inspect** | Metadata (and remove it), what takes up space, structure, page sizes, version, fonts, colors |
| **Stamp** | Watermarks (and remove them), page numbers, header and footer, date, Bates numbering |
| **Sheet and margins** | Several pages per sheet, booklet, crop, change paper size, margins |
| **Passwords and permissions** | Add, remove or change a password with 256-bit AES, restrict printing and copying |
| **Sign and compress** | Draw a signature, highlight and comment, redact, flatten forms, make smaller |
| **Create a PDF** | From images, text or Markdown |
| **Office, HTML and LaTeX** | Word, PowerPoint, Excel and web pages to PDF, and a LaTeX editor |

**Audio and video**

| Group | Tools |
|---|---|
| **Audio** | Inside a file, waveform, spectrogram, trim, join, convert, audio of a video, volume, fades, speed, pitch, silences |
| **Video** | Inside a file, trim, crop, compress, resize, convert, rotate, speed, remove the sound, frames, thumbnails, GIF |
| **Record** | The screen, whole or a part, as video or GIF with fewer frames or a smaller size; screenshots; the camera and your voice, or take a photo |
| **Make sounds** | Tones, noise, sweeps, binaural beats, phone keys and a metronome, to hear or save as WAV |

**Text**

| Group | Tools |
|---|---|
| **Clean and count** | Words, reading time, repeated lines, sorting, find and replace, remove HTML tags, straight quotes |
| **Upper and lower case** | Title, sentence, camelCase, snake_case, URL slug and others |
| **Extract and review** | Addresses, emails, phones, hashtags, repeated words and phrases, hidden characters, black out private data |
| **Compare** | Differences between two texts or two JSON |
| **Fancy letters** | Bold, script, bubbles and other Unicode alphabets, and back to plain letters |
| **Social media** | Limits of each network, captions, hashtags and threads |
| **Markdown** | Preview, to and from HTML, table of contents, links, format |

**Data**

| Group | Tools |
|---|---|
| **JSON** | Format, minify, validate, sort keys, escape |
| **Explore JSON** | Tree, JSONPath, JSON Schema, TypeScript, flatten |
| **CSV and statistics** | Sortable table, charts, clean, split and join columns, to and from JSON, statistics |
| **SQL and test data** | CSV or JSON to INSERT, lists to IN (…), made-up data |

**Code**

| Group | Tools |
|---|---|
| **Format code** | SQL, YAML, XML, HTML and CSS |
| **Try a web page** | Write HTML, CSS and JavaScript and open the result in your browser |
| **Regular expressions** | Test, extract, split, escape and a ready-made list |
| **Encode and decode** | Base64, URL, HTML and hexadecimal, an image as Base64 |
| **Binary, Morse and Unicode** | Binary, octal, Base32, ROT13, Morse, number bases, inspect characters, `\u` escapes and U+ code points |
| **Hashes and IDs** | SHA-1 and SHA-2 of texts and files, HMAC, UUID and Nano ID |
| **Git and versions** | Commit messages, branch names, .gitignore, version ranges, commands |

**Web and network**

| Group | Tools |
|---|---|
| **Web addresses** | Parts, remove trackers or only UTM, add UTM, queries and GitHub links |
| **Requests as code** | From curl or plain HTTP to curl, fetch, axios, HTTPie, Python, Go and PHP |
| **Networks and permissions** | Subnets, CIDR and IPv6 |
| **Quick reference** | HTTP status codes and headers, MIME types, ASCII, cron, user agents |

**Calculate**

| Group | Tools |
|---|---|
| **Units and screens** | Length, weight, temperature, speed, area, volume, bytes, DPI, resolution and aspect ratio |
| **Mathematics** | Scientific calculator with variables, percentages, primes, fractions, equations, numbers in words |
| **Money and business** | Loans, mortgages, savings, discounts, tips, VAT, margins, salaries, freelance rates |
| **Marketing** | Return on investment and on ads, conversion rate, CTR, CPM and CPC |
| **Dates and clocks** | Unix time, time zones, working days, age, stopwatch, timer and Pomodoro |
| **Daily life** | Body mass index, calories, fuel, electricity and running pace |
| **Random** | Numbers, colors, names, dice, pick from a list, filler text (lorem ipsum) |

**Security**

| Group | Tools |
|---|---|
| **Passwords and keys** | Passwords, word passwords, PIN, secrets, two-step codes, Ed25519, P-256 and RSA keys |
| **Encrypt** | Files and text with a password, in the [age](https://age-encryption.org) format |
| **JWT** | Read, check and create |

**Business**

| Group | Tools |
|---|---|
| **QR and barcodes** | QR for text, Wi-Fi and contacts, read a QR from an image, Code 128, Code 39, EAN and UPC |
| **Business documents** | Invoice, receipt, quote, purchase order, packing slip and others, in PDF |

**Files and computer**

| Group | Tools |
|---|---|
| **ZIP and files** | Create, extract and look inside ZIP files, find duplicates, rename and compare |
| **Inside a file** | Real type, bytes in hexadecimal, largest files and types in a folder |
| **This computer** | System, processor, memory, screen, desktop, language and time zone, keyboard tester, file permissions (chmod) |

</details>

## Install

Download naica for your system. There is nothing else to install, and no account.

| System | Download |
|---|---|
| **Ubuntu 24.04 or later, Debian 13 or later** | [naica-linux-x64.deb](https://github.com/jesusrloza/naica/releases/latest/download/naica-linux-x64.deb) |
| **Other Linux** (x64, glibc 2.39 or later) | [naica-linux-x64.tar.gz](https://github.com/jesusrloza/naica/releases/latest/download/naica-linux-x64.tar.gz) |
| **Windows** (x64) | [naica-windows-x64.zip](https://github.com/jesusrloza/naica/releases/latest/download/naica-windows-x64.zip) |
| **macOS** (Apple Silicon) | [naica-macos-arm64.zip](https://github.com/jesusrloza/naica/releases/latest/download/naica-macos-arm64.zip) |

**Ubuntu and Debian.** In the folder with the download, run `sudo apt install ./naica-linux-x64.deb`. Then look for naica
in your applications. To remove it, run `sudo apt remove naica`.

**Other Linux.** Run `mkdir -p ~/.local && tar xzf naica-linux-x64.tar.gz -C ~/.local --strip-components=1`. If naica does
not appear in your applications, log out and back in.

**Windows.** Right-click the ZIP, choose **Extract All** and open `naica.exe`. The first time, Windows may say that it
protected your PC: choose **More info** and then **Run anyway**.

**macOS.** Open the ZIP and move naica to Applications. The first time, macOS will not open it: go to **System Settings →
Privacy & Security** and choose **Open Anyway**.

Windows and macOS show those warnings because naica is not signed with a paid certificate. If you prefer, build it
yourself. To update, download the new version and repeat the steps. [All versions](https://github.com/jesusrloza/naica/releases).

### Build it yourself

This also works on a Mac with Intel. You need a recent version of [Rust](https://rustup.rs) and a C compiler:
`sudo apt install build-essential` on Ubuntu, `xcode-select --install` on macOS, or the Visual Studio C++ build tools on
Windows.

```bash
git clone https://github.com/jesusrloza/naica
cd naica
./install.sh
```

On Windows, the last line is `powershell -ExecutionPolicy Bypass -File install.ps1`.

On Linux and Windows, naica appears among your applications. On macOS, run `naica` in a terminal. To update, run `git pull`
and then the installer again. To remove it, with its settings, run `uninstall.sh` or `uninstall.ps1`.

### Optional programs

Everything else works without them.

| For | You need |
|---|---|
| Audio, video, recording and listening | [ffmpeg](https://ffmpeg.org). The complete one: `brew install ffmpeg-full` on macOS, `winget install ffmpeg` on Windows. Smaller builds may not create OGG or AV1 |
| Word, PowerPoint and Excel to PDF | [LibreOffice](https://www.libreoffice.org) |
| HTML to PDF | Chrome, Chromium (not as a snap), Edge or Brave. What the page has on the internet is left out |
| LaTeX | [tectonic](https://tectonic-typesetting.github.io) or TeX Live. One document, without images of its own |
| Recording the screen on Wayland | GStreamer with PipeWire, which GNOME and KDE usually bring. Only whole screens |

### Systems

I develop and use naica on Ubuntu with GNOME. CI also runs the tests on Windows and macOS, but nobody has
used it there day to day, so please [open an issue](https://github.com/jesusrloza/naica/issues) if something fails.
Recording has only been tried on Linux, and picking a color from the screen only works there.

## Limits

<details>
<summary><b>What each tool does not do</b></summary>

- The background moves slowly while the window is in front. Turn off animations in GNOME or macOS to stop it, and the
  bounce of the buttons. On Windows nothing moves.
- A PDF with a password must be unlocked first, with **Remove password**.
- Redacting turns the affected pages into images. Words inside pictures are not found. Always check the result.
- Signing puts the drawing of a signature, not a digital certificate. Editing a digitally signed PDF breaks its signature.
- Restrictions on printing or copying are a request that many programs ignore.
- There is no text recognition: scanned pages have no text to extract.
- Several pages per sheet and booklets lose links and bookmarks.
- Deleting, extracting, splitting or merging PDF pages drops bookmarks, and form fields may stop being editable.
- Of an animated image, only the first frame is converted.
- Removing a background works on even colors. There is no AI model that recognizes people or objects.
- Erasing a spot imitates plain or soft surroundings, not textures.
- Pixelated or blurred text can sometimes be recovered. Use solid color for secrets.
- Edit PDF adds things on top of the pages; it does not change the text they already have. Covering hides, redacting deletes.
- Edited videos lose their subtitles, and HDR colors can look washed out. Trimming audio drops its cover.
- An SVG that links to other files is drawn without them.
- Regular expressions use Rust syntax: no lookaround or backreferences.
- Formatting YAML loses its comments.
- Business documents have no logo, and do not replace an official electronic invoice such as CFDI in Mexico.
- A JWT signature is only checked with HS256, HS384 and HS512.
- The timer has no sound: it calls for attention from the task bar, and naica must be open.
- Prime numbers are checked up to 1,000,000,000,000 and factorials up to 3000.
- Blacking out private data finds emails, phone numbers and cards by their shape. Always check the result.

</details>

## Development

```bash
cargo test
cargo run
```

| Where | What |
|---|---|
| `tools.rs` | The catalogue of tools |
| `forms.rs` | The fields of each calculator |
| `window.rs`, `editor.rs`, `bench.rs`, `settings.rs`, `views.rs` | The window |
| `theme.rs`, `glass.rs` | Colors and buttons; the background, the glass and the icon |
| The other modules | The work itself. They know nothing about the window |

Versions follow [Semantic Versioning](https://semver.org). [RELEASING.md](RELEASING.md) explains how to publish one and when
CI runs. To report a security problem, see [SECURITY.md](SECURITY.md).

## Credits and license

[MIT](LICENSE). The window uses [Geist](https://github.com/vercel/geist-font), under the
[SIL OFL](assets/LICENSE-OFL-Geist.txt). The files it creates use Atkinson Hyperlegible Next, also under the
[SIL OFL](assets/LICENSE-OFL.txt). Code as an image uses [Hack](https://github.com/source-foundry/Hack), which comes with egui. Interface icons
are from [Lucide](https://lucide.dev). The word lists are from
[BIP-39](https://github.com/bitcoin/bips/blob/master/bip-0039.mediawiki) (MIT). The naica icon is original: ten Penrose rhombs, drawn by
`src/glass.rs`.
