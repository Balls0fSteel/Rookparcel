*Ez az [Icon packs](Icon-packs) oldal magyar fordítása. Eltérés esetén az angol oldal az irányadó.*

# Ikoncsomagok

Az ikoncsomag a Rookparcel eszköztárának, a torrentek állapotainak és a listáknak az ikonjait cseréli le részben vagy egészben a saját képeire. Ez az oldal leírja, hogyan telepíthet és választhat ki egy csomagot, és hogyan készíthet sajátot.

*Új az 1.2.100-ban, még nincs kiadott verzióban.*

## Mit változtat meg egy csomag

| Program | Mit cserélhet le egy csomag |
|---|---|
| Windows | az eszköztárat, a torrentek állapotait (a listán, a Trackerek lapon, az állapotsor hálózati ikonján), a kategóriák listáját, a részletek lapjait, a Tulajdonságok oldalainak listáját és a menüikonokat |
| Linux és a BSD-k (GTK) | az eszköztárat, a torrentek állapotait, a kategóriák listáját, a részletek lapjait és a Tulajdonságok oldalainak listáját |
| macOS | a torrentek állapotait, az oldalsávot, és az eszköztárat, ha a csomagban vannak eszköztárikonok; a menük és a Tulajdonságok oldalai megtartják a rendszer szimbólumait |
| Webes felület | semmit: saját témái vannak ([Webes felület](Webes-felület)) |

A Peerek lap zászlói és a Rookparcel programikonja nem tartoznak a csomagokhoz. A csomagnak nem kell mindent lecserélnie: amilyen ikonja nincs, az a beépített marad.

## Csomag telepítése

1. Nyissa meg azt a mappát, ahol a Rookparcel a beállításait tárolja: **Fájl > Profilok > Profil mappájának megnyitása**, amíg az alapértelmezett profil fut, vagy lásd [Hol tárolja a Rookparcel a fájljait](Hol-tárolja-a-Rookparcel-a-fájljait).
2. Hozzon létre ott egy `icons` nevű mappát, ha nincs.
3. Csomagolja ki bele a csomagot úgy, hogy a mappája (például `bold-1-2`) közvetlenül az `icons` alatt legyen.

| Program | Az `icons` mappa |
|---|---|
| Windows | `%APPDATA%\Rookparcel\icons`; hordozható módban a `rookparcel.exe` mellett |
| Linux és a BSD-k | `~/.config/rookparcel/gtk/icons` |
| macOS | `~/Library/Application Support/Rookparcel/mac/icons` |

Minden [profil](Profilok) ennek az egy mappának a csomagjait használja, a távoli ablakok ([Távvezérlés](Távvezérlés)) pedig az ezen a számítógépen kiválasztott ikonokat mutatják.

## Csomag kiválasztása

A csomagot a **Beállítások > Tulajdonságok > Felület > Ikonok** alatt választhatja ki (macOS-en **Rookparcel > Tulajdonságok > Felület**). A **Beépített** a Rookparcel saját ikonjait jelenti. A változás azonnal látszik, újraindítás nélkül. A lista minden csomagot a `pack.ini` által adott néven mutat, és a Tulajdonságok minden megnyitásakor újra beolvasódik.

Ha a kiválasztott csomag mappája hiányzik a Rookparcel indulásakor, a beépített ikonok kerülnek használatra, és a **Napló** lap megmondja az okát. A nem használható képet (lásd lent a korlátokat) szintén ott nevezi meg, és helyette a beépített ikonja látszik.

## Csomagok a kiadási oldalról

A [GitHub](https://github.com/Balls0fSteel/Rookparcel/releases) minden kiadásában két csomag van a programok mellett:

- `rookparcel-icon-pack-bold-<version>.zip`, **Bold 1.2**: a Rookparcel 1.2.98-as és korábbi verzióinak eszköztárikonjai.
- `rookparcel-icons-<version>.zip`, **Built-in (copy)**: minden beépített ikon a csomagok szerkezetében, világosan és sötéten, minden méretben. Ebből indulhat ki a saját csomagjával.

## Csomag készítése

A csomag PNG-fájlok mappája. A neve a csomag azonosítója: 1–40 karakter az `a`–`z`, `0`–`9` és `-` közül. Benne:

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

- **Méretek.** A számmal jelölt mappa a méret pixelben. A beépített ikonok 16, 20, 24 és 32 pixeles méretben vannak meg (az eszköztáré 48-ban is). A Rookparcel a szükséges méretet veszi; ha a csomagban nincs, a következő nagyobb képet kicsinyíti le, ennek híján a legnagyobb kisebbet nagyítja fel. Egyetlen 32 pixeles készlet elfogadhatóan fedi az összes képernyőskálát; külön kis méretekkel élesebb a kép.
- **Sötét.** A `-dark` mappákat akkor használja, amikor az ablak sötét ([Sötét mód](Sötét-mód)). A sötét kép nélküli ikon mindkét esetben a világosat használja.
- **Nevek.** Minden fájl az ikon azonosítójáról kapja a nevét, lásd lent. A többi fájlt békén hagyja.
- A **`pack.ini`** (nem kötelező) leírja a csomagot, soronként egy `kulcs=érték`:

  ```ini
  name=My Pack
  author=Your name
  version=1.0
  license=CC BY 4.0
  url=https://example.org/my-pack
  ```

  `name` nélkül a mappa neve látszik.

A legegyszerűbb a **Built-in (copy)** csomagból kiindulni: nevezze át a mappáját és a `name` értékét, cserélje le a módosítani kívánt képeket, és törölje azokat, amelyeket úgy hagy, ahogy vannak.

### Korlátok

A Rookparcel óvatosan olvassa a csomag fájljait, mert bárkitől származhatnak:

- Legfeljebb 256 × 256 pixeles és egyenként legfeljebb 1 MB-os PNG-fájlok, csomagonként legfeljebb 600 fájl és 16 MB.
- 8 bites színek: RGBA, RGB, szürkeárnyalat, átlátszósággal vagy anélkül, vagy paletta. A 16 bites és az összefésült (interlaced) PNG-ket nem olvassa: mentse őket csatornánként 8 biten, összefésülés nélkül.
- A csomagon belüli hivatkozásokat (parancsikonok, szimbolikus linkek, junctionök) nem követi.

### Az ikonazonosítók

![Minden ikon az azonosítójával](images/icon-pack-ids.png)

`toolbar/` (11): `add-torrent`, `add-url`, `create-torrent`, `remove`, `start`, `pause`, `stop`, `queue-up`, `queue-down`, `preferences`, `rss`

`states/` (24): `downloading`, `force-downloading`, `seeding`, `force-seeding`, `downloading-metadata`, `force-downloading-metadata`, `checking-files`, `checking-resume-data`, `queued-checking`, `queued-resume-checking`, `queued-download`, `queued-seed`, `paused-incomplete`, `paused-complete`, `stopped-incomplete`, `stopped-complete`, `moving`, `error`, `tracker-not-contacted`, `tracker-working`, `tracker-updating`, `tracker-error`, `network-ok`, `network-no-incoming`

`ui/` (70): `all-torrents`, `downloading`, `completed`, `active`, `inactive`, `suspicious`, `labels`, `rss`, `general`, `trackers`, `peers`, `pieces`, `files`, `speed`, `logger`, `appearance`, `directories`, `connection`, `bandwidth`, `bittorrent`, `queueing`, `scheduler`, `web-ui`, `advanced`, `disk`, `gaming`, `add-torrent`, `add-url`, `create-torrent`, `remote`, `preferences`, `about`, `power`, `open-folder`, `force-start`, `start`, `pause`, `stop`, `queue-up`, `queue-down`, `queue-top`, `queue-bottom`, `remove`, `delete-data`, `recheck`, `reannounce`, `set-location`, `download-limit`, `upload-limit`, `new-label`, `remove-label`, `properties`, `add-feed`, `refresh`, `download`, `priority-high`, `priority-normal`, `priority-low`, `skip`, `select-all`, `clear-selection`, `website`, `check-updates`, `notices`, `import`, `window`, `edit`, `feed-disabled`, `no-label`, `lock`

A `states/` és a `ui/` egyaránt tartalmaz `downloading` ikont: az első a torrent állapota a listán, a második a **Letöltés alatt** kategória.

## µTorrent-skinek

A µTorrent 2.2.1 skinjeit (`toolbar.bmp`, `tstatus.bmp`) nem olvassa be. Tervben van egy átalakító, amely egy skinből csomagot készít.
