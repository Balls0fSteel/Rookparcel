*Dies ist eine Übersetzung der englischen Seite [Icon packs](Icon-packs). Maßgeblich ist die englische Seite.*

# Symbolpakete

Ein Symbolpaket ersetzt einen Teil oder alle Symbole der Symbolleiste, der Torrent-Zustände und der Listen von Rookparcel durch Ihre eigenen Bilder. Diese Seite sagt, wie Sie ein Paket installieren und auswählen und wie Sie selbst eines erstellen.

*Neu in 1.2.100, noch nicht in einer veröffentlichten Version.*

## Was ein Paket ändert

| Programm | Was ein Paket ersetzen kann |
|---|---|
| Windows | die Symbolleiste, die Torrent-Zustände (die Liste, der Reiter Tracker, das Netzwerksymbol der Statusleiste), die Kategorienliste, die Detail-Reiter, die Seitenliste der Einstellungen und die Menüsymbole |
| Linux und die BSDs (GTK) | die Symbolleiste, die Torrent-Zustände, die Kategorienliste, die Detail-Reiter und die Seitenliste der Einstellungen |
| macOS | die Torrent-Zustände, die Seitenleiste und die Symbolleiste, wenn das Paket Symbole für sie hat; Menüs und Einstellungsseiten behalten die Symbole des Systems |
| Weboberfläche | nichts: sie hat eigene Designs ([Weboberfläche](Weboberfläche)) |

Die Flaggen des Reiters Peers und das Programmsymbol von Rookparcel gehören nicht zu den Paketen. Ein Paket muss nicht alles ersetzen: Ein Symbol, das es nicht enthält, bleibt das eingebaute.

## Ein Paket installieren

1. Öffnen Sie den Ordner, in dem Rookparcel seine Einstellungen ablegt: **Datei > Profile > Profilordner öffnen**, solange das Standardprofil läuft, oder siehe [Wo Rookparcel seine Dateien ablegt](Wo-Rookparcel-seine-Dateien-ablegt).
2. Legen Sie dort einen Ordner namens `icons` an, falls es keinen gibt.
3. Entpacken Sie das Paket hinein, sodass sein Ordner (zum Beispiel `bold-1-2`) direkt in `icons` liegt.

| Programm | Der Ordner `icons` |
|---|---|
| Windows | `%APPDATA%\Rookparcel\icons`; neben `rookparcel.exe` im portablen Modus |
| Linux und die BSDs | `~/.config/rookparcel/gtk/icons` |
| macOS | `~/Library/Application Support/Rookparcel/mac/icons` |

Jedes [Profil](Profile) nutzt die Pakete dieses einen Ordners, und Fernfenster ([Fernsteuerung](Fernsteuerung)) zeigen die Symbole, die auf diesem Computer gewählt sind.

## Ein Paket auswählen

Wählen Sie das Paket unter **Optionen > Einstellungen > Oberfläche > Symbole** (unter macOS **Rookparcel > Einstellungen > Oberfläche**). **Eingebaut** sind die eigenen Symbole von Rookparcel. Die Änderung wirkt sofort, ohne Neustart. Die Liste zeigt jedes Paket unter dem Namen, den seine `pack.ini` angibt, und wird bei jedem Öffnen der Einstellungen neu gelesen.

Fehlt der Ordner des gewählten Pakets beim Start von Rookparcel, werden die eingebauten Symbole verwendet, und der Reiter **Protokoll** nennt den Grund. Auch ein Bild, das sich nicht verwenden lässt (siehe die Grenzen unten), wird dort genannt, und stattdessen erscheint sein eingebautes Symbol.

## Pakete von der Release-Seite

Jede Version auf [GitHub](https://github.com/Balls0fSteel/Rookparcel/releases) hat zwei Pakete neben den Programmen:

- `rookparcel-icon-pack-bold-<version>.zip`, **Bold 1.2**: die Symbolleistensymbole von Rookparcel 1.2.98 und früher.
- `rookparcel-icons-<version>.zip`, **Built-in (copy)**: alle eingebauten Symbole im Paketaufbau, hell und dunkel, in jeder Größe. Beginnen Sie mit ihm Ihr eigenes Paket.

## Ein Paket erstellen

Ein Paket ist ein Ordner mit PNG-Dateien. Sein Name ist die ID des Pakets: 1 bis 40 Zeichen aus `a` bis `z`, `0` bis `9` und `-`. Darin:

```text
icons/my-pack/
  pack.ini
  toolbar/24/start.png        the toolbar
  toolbar-dark/24/start.png   the toolbar in a dark theme (optional)
  states/16/seeding.png       the torrent, tracker and network states
  states-dark/16/seeding.png
  ui/16/all-torrents.png      the categories, tabs, Preferences pages and menus
  ui-dark/16/all-torrents.png
```

- **Größen.** Die Zahl im Ordnernamen ist die Größe in Pixeln. Die eingebauten Symbole gibt es in 16, 20, 24 und 32 Pixeln (die Symbolleiste auch in 48). Rookparcel nimmt die Größe, die es braucht; hat das Paket sie nicht, verkleinert es das nächstgrößere Bild oder vergrößert sonst das größte kleinere. Ein Satz in 32 Pixeln genügt für jede Bildschirmskalierung; getrennte kleine Größen sehen schärfer aus.
- **Dunkel.** Die `-dark`-Ordner werden verwendet, solange das Fenster dunkel ist ([Dunkler Modus](Dunkler-Modus)). Ein Symbol ohne dunkles Bild nutzt in beiden Fällen das helle.
- **Namen.** Jede Datei heißt wie die ID des Symbols, siehe unten. Andere Dateien bleiben unberührt.
- **`pack.ini`** (optional) beschreibt das Paket, ein `Schlüssel=Wert` pro Zeile:

  ```ini
  name=My Pack
  author=Your name
  version=1.0
  license=CC BY 4.0
  url=https://example.org/my-pack
  ```

  Ohne `name` wird der Ordnername angezeigt.

Am einfachsten beginnen Sie mit dem Paket **Built-in (copy)**: Benennen Sie seinen Ordner und seinen `name` um, ersetzen Sie die Bilder, die Sie ändern wollen, und löschen Sie die, die Sie so lassen.

### Grenzen

Rookparcel liest Paketdateien vorsichtig, da sie von jedem stammen können:

- PNG-Dateien von höchstens 256 mal 256 Pixeln und je 1 MB, höchstens 600 Dateien und 16 MB je Paket.
- 8-Bit-Farbe: RGBA, RGB, Graustufen, mit oder ohne Transparenz, oder Palette. 16-Bit- und interlaced PNGs werden nicht gelesen: Speichern Sie sie mit 8 Bit pro Kanal und ohne Interlacing.
- Verknüpfungen (Shortcuts, symbolische Links, Junctions) innerhalb des Pakets werden nicht verfolgt.

### Die Symbol-IDs

![Alle Symbole mit ihrer ID](images/icon-pack-ids.png)

`toolbar/` (11): `add-torrent`, `add-url`, `create-torrent`, `remove`, `start`, `pause`, `stop`, `queue-up`, `queue-down`, `preferences`, `rss`

`states/` (24): `downloading`, `force-downloading`, `seeding`, `force-seeding`, `downloading-metadata`, `force-downloading-metadata`, `checking-files`, `checking-resume-data`, `queued-checking`, `queued-resume-checking`, `queued-download`, `queued-seed`, `paused-incomplete`, `paused-complete`, `stopped-incomplete`, `stopped-complete`, `moving`, `error`, `tracker-not-contacted`, `tracker-working`, `tracker-updating`, `tracker-error`, `network-ok`, `network-no-incoming`

`ui/` (70): `all-torrents`, `downloading`, `completed`, `active`, `inactive`, `suspicious`, `labels`, `rss`, `general`, `trackers`, `peers`, `pieces`, `files`, `speed`, `logger`, `appearance`, `directories`, `connection`, `bandwidth`, `bittorrent`, `queueing`, `scheduler`, `web-ui`, `advanced`, `disk`, `gaming`, `add-torrent`, `add-url`, `create-torrent`, `remote`, `preferences`, `about`, `power`, `open-folder`, `force-start`, `start`, `pause`, `stop`, `queue-up`, `queue-down`, `queue-top`, `queue-bottom`, `remove`, `delete-data`, `recheck`, `reannounce`, `set-location`, `download-limit`, `upload-limit`, `new-label`, `remove-label`, `properties`, `add-feed`, `refresh`, `download`, `priority-high`, `priority-normal`, `priority-low`, `skip`, `select-all`, `clear-selection`, `website`, `check-updates`, `notices`, `import`, `window`, `edit`, `feed-disabled`, `no-label`, `lock`

`states/` und `ui/` haben beide ein `downloading`: Das erste ist der Zustand eines Torrents in der Liste, das zweite die Kategorie **Herunterladen**.

## µTorrent-Skins

Skins von µTorrent 2.2.1 (`toolbar.bmp`, `tstatus.bmp`) werden nicht gelesen. Ein Konverter, der aus einem Skin ein Paket macht, ist geplant.
