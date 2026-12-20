*Ez az angol [Backing up and moving Rookparcel](Backing-up-and-moving-Rookparcel) oldal fordítása. Az angol oldal az irányadó.*

# A Rookparcel mentése és költöztetése

Ez az oldal azt mutatja be, hogyan mentheti a Rookparcel beállításait és torrentlistáját egyetlen fájlba, és hogyan állíthatja vissza őket: újratelepítés után, másik számítógépen, a Windows, a Linux és a macOS között, illetve a Microsoft Store-os és a rendes Windows-verzió között. A letöltött fájlok nem tartoznak bele; azok ott maradnak, ahová mentette őket.

*Új az 1.3.54-ben; még nincs kiadott verzióban.*

## Mit tartalmaz a mentés

A mentés egyetlen zip-fájl. A kiexportált profilból ezt tartalmazza:

- a beállításokat, többek között a [beállításokat](A-beállítások-leírása) és az ablak saját beállításait;
- a torrentlistát: minden torrentnél a `.torrent` adatait, az állapotát (előrehaladás, fájlprioritások, leállított vagy futó, korlátok, trackerek, címke és címkék, sorrend a várólistában) és a fájljai helyét;
- az [RSS letöltő](RSS-letöltő) hírcsatornáit és szűrőit;
- a távoli kapcsolatokat ([Távvezérlés](Távvezérlés));
- a saját webes felületi témáit és a saját IP-szűrőfájlját, ha az az alapértelmezett;
- a statisztikát (**Súgó > Statisztika**) és az [átviteli korlát](Átviteli-korlát) napi előzményeit.

Nem tartalmazza:

- magukat a letöltött fájlokat;
- azokat a gyorsítótárakat, amelyeket a Rookparcel újra létrehoz (a DHT-állapot, a GeoIP-adatok, a letöltött tiltólisták és trackerlisták);
- azokat a fájlokat, amelyek csak a futó programhoz tartoznak (a zárolófájl);
- a többi [profilját](Profilok) és a `rookparcel-nox` fájljait. Az exportálás azt a profilt érinti, amelyikben futtatja.

## Mentés exportálása

1. Válassza a **Fájl > Exportálás/importálás > Biztonsági mentés exportálása...** parancsot.
2. Döntsön a **Jelszavak és kulcsok belefoglalása** jelölőnégyzetről. Alapból ki van kapcsolva. Ha bejelöli, a jelszavak és a kulcsok (például a webes felület jelszava, a távoli kapcsolatok jelszavai és a keresősegéd kulcsa) egyszerű szövegként kerülnek a zipbe: bárki elolvashatja őket, aki megkapja a fájlt, ezért őrizze biztonságban. Ha ki van kapcsolva, az importálás után újra be kell írnia őket.
3. Kattintson a **Mentés...** gombra, válasszon mappát és fájlnevet, majd erősítse meg. A fájl neve nagyjából `Rookparcel-backup-<profil>-<dátum>.zip`.
4. A Rookparcel először elmenti a torrentek állapotát („A torrentek állapotának mentése...”), majd megírja a zipet. Egy üzenet megmondja, hány torrentet mentett, és hová.

Az exportálás semmit nem állít le és nem módosít: a Rookparcel tovább fut.

### A zip fájljai szövegek

A zip egyszerű szövegfájlokból áll, amelyeket bármelyik szövegszerkesztővel megnyithat és szerkeszthet, így a mentés könnyen átnézhető vagy javítható. A zipben lévő `README.txt` (angolul) elmagyarázza, mi az egyes fájl, és hogyan kell szerkeszteni. A fő részek:

| A zipben | Mi ez |
|---|---|
| `rookparcel-backup.ini` | mi a mentés: a verziója, a rendszer és a Rookparcel-verzió, amelyből származik, a torrentek száma |
| `README.txt` | útmutató a többi fájlhoz (angolul) |
| `settings/` | a beállítások, az RSS-hírcsatornák, a távoli kapcsolatok, a témák |
| `library/` | a statisztika és az átviteli korlát előzményei |
| `torrents/` | minden torrenthez egy `.torrent` fájl és egy rövid szövegfájl az állapotával |

Ha szerkeszt egy fájlt, a Rookparcel az importáláskor észreveszi és szól, de akkor is beolvassa, ha a fájl érvényes.

## Mentés importálása

1. Válassza a **Fájl > Exportálás/importálás > Biztonsági mentés importálása...** parancsot.
2. A **Hol van a biztonsági mentés?** oldalon válassza ki, hol van:
   - **Biztonsági mentés fájlja (.zip)**, amelyet a Rookparcel készített Windowson, Linuxon vagy macOS-en;
   - **A Rookparcel Microsoft Store-verziója ezen a számítógépen**, csak a rendes Windows-verzióban, és csak ha a Store-os verzió fájljai megvannak (lásd lejjebb: [A Microsoft Store-os verzió](#a-microsoft-store-os-verzió));
   - a Store-os verzióban **A hagyományos Windows-verzió (telepítővel vagy zipből)** vagy **Másik számítógép vagy rendszer**: ezek leírják, hogyan kell előbb exportálni.
3. Kattintson a **Mentés kiválasztása...** gombra, és válassza ki a zipet.
4. A Rookparcel minden fájlt ellenőriz benne. Ha a mentés rendben van, látja, mi az („A Rookparcel ... készítette ... rendszeren, ...: a beállítások és ... torrent”), és az esetleges figyelmeztetéseket, például kézzel szerkesztett fájlt vagy el nem mentett jelszavakat, amelyeket újra be kell írnia. Olvassa el őket, majd folytassa.
5. Ha a mentés másik rendszerről, vagy most nem csatlakoztatott meghajtóról származik, a mappáiról szóló oldal következik. A mentés mentési mappái a **A biztonsági mentésben** vannak felsorolva; mindegyikhez válasszon mappát az **Ezen a számítógépen** alatt a **Tallózás...** gombbal. A bennük lévő mappák követik. Ha egy azonos rendszerű mappa csak most hiányzik, a Rookparcel megtartja, hacsak nem választ másikat.
6. A **Hogyan legyen importálva?** oldalon válassza a három mód egyikét, és kattintson az **Importálás** gombra:

| Választás | Mit csinál |
|---|---|
| **A torrentek hozzáadása a listához** | Hozzáadja a mentés torrentjeit. Ennek a profilnak a beállításai változatlanok maradnak. A már a listában lévő torrenteket kihagyja. |
| **Új profil készítése belőle** | Új [profilt](Profilok) készít a mentés beállításaival és torrentjeivel, és saját ablakban elindítja. Ez a profil változatlan marad. Az újat a **Fájl > Profilok** alatt találja. |
| **A profil lecserélése vele** | Kicseréli ennek a profilnak a beállításait és torrentlistáját a mentésére. A Rookparcel újraindul hozzá. Ami ennek a profilnak most megvan, az egy `before-restore-<dátum és idő>` nevű mappában marad az új fájlok mellett (Windowson a torrentlista régi fájljai a `state\before-restore-<dátum és idő>` mappában vannak). |

7. A Rookparcel megerősítést kér, és megmutatja a mappákat, ahol a torrentek fájljait várja. Az importálás után a Rookparcel a folytatás előtt ellenőrzi a torrenteket a fájljaik alapján, mint minden importálás után: a nagy torrentek egy ideig **Ellenőrzés** állapotot mutatnak.

Ha a profil cseréje nem tud befejeződni (például mert egy program fogva tart egy fájlt), a Rookparcel a következő indításkor szól, és addig semmi mást nem módosít, amíg be nem fejeződik. Zárja be, ami fogva tarthatja a fájlokat (fájlkezelő, mentő- vagy vírusvizsgáló), majd indítsa újra a Rookparcelt. A visszaállítás után a Rookparcel megmondja, melyik mappában vannak a korábbi fájlok.

## Ha az importálást elutasítják

A Rookparcel az egész mentést ellenőrzi, mielőtt bármit módosítana. Ha egy fájl sérült vagy értelmetlen, az importálást elutasítja, és **semmi nem változik**. Egy jelentés felsorol minden hibát a fájllal, a sorral, magával a sorral és azzal, amit vártak.

1. Kattintson a **Jelentés másolása** gombra a jelentés másolásához.
2. Nyissa meg a zipnek a jelentésben megnevezett fájlját, és javítsa ki a sort bármelyik szövegszerkesztővel. Ha bizonytalan, adja oda a jelentést és a fájlt valakinek, vagy egy MI-asszisztensnek, és kérje a javított sorokat. A zipben lévő `README.txt` leírja a formátumot.
3. Tegye vissza a javított fájlt a zipbe, és futtassa újra a **Biztonsági mentés importálása...** parancsot.

Az eredeti zip másolatát őrizze meg, amíg az importálás nem sikerül.

## Költözés másik számítógépre

1. A régi számítógépen válassza a **Fájl > Exportálás/importálás > Biztonsági mentés exportálása...** parancsot, és mentse a zipet. A **Jelszavak és kulcsok belefoglalása** négyzetet csak akkor jelölje be, ha nem akarja újra beírni őket, és biztonságban őrzi a fájlt.
2. Telepítse a Rookparcelt az új számítógépre ([A Rookparcel telepítése](A-Rookparcel-telepítése)).
3. Másolja át a zipet (pendrive, megosztott mappa, e-mail), és másolja át a letöltött fájlokat is.
4. Az új számítógépen válassza a **Fájl > Exportálás/importálás > Biztonsági mentés importálása...** parancsot, és kövesse a fenti lépéseket. Válassza az **A profil lecserélése vele** lehetőséget, hogy az új Rookparcel olyan legyen, mint a régi, vagy az **A torrentek hozzáadása a listához** lehetőséget, hogy megtartsa a saját beállításait.

A Windowsról, Linuxról és macOS-ről készült mentések egymáson is működnek. Ha a rendszer más, vagy a mappák nem ugyanazok az új számítógépen, a mappák oldalán minden mentési mappának megadhatja az új helyét. Előbb tegye oda a letöltéseket, különben a torrenteknek nem lesz mit ellenőrizniük.

Az olyan példánynál, amely sosem vált rendszert, az egész beállítási mappa másolása is megfelel ([Hol tárolja a Rookparcel a fájljait](Hol-tárolja-a-Rookparcel-a-fájljait#biztonsági-mentés)); a [hordozható](Hol-tárolja-a-Rookparcel-a-fájljait#hordozható-mód) mappát másolással költöztetheti.

## A Microsoft Store-os verzió

Ha a Microsoft Store-verzió hozza létre először a profilt, akkor saját beállításokat és torrentlistát tárol. Ha a telepítővel felrakott verzió futott először, a Store-verzió a már meglévő fájlokat is láthatja. Eltávolításkor a Windows törli a Store-verzió saját mappáját. Ennek helye `%LOCALAPPDATA%\Packages\...\LocalCache\Roaming\Rookparcel`. **Exportáljon mentést, mielőtt eltávolítja**, különben a beállítások és a torrentlista elvesznek. A letöltött fájlok ott maradnak, ahol vannak.

A két verzió közti átálláshoz:

- **A rendes verzióból a Store-os verzióba:** a rendes verzióban válassza a **Fájl > Exportálás/importálás > Biztonsági mentés exportálása...** parancsot. A Store-os verzióban válassza a **Fájl > Exportálás/importálás > Biztonsági mentés importálása...** parancsot, és a zipet. Ha az **A hagyományos Windows-verzió (telepítővel vagy zipből)** lehetőséget választja, a Store-os verzió elmagyarázza ezeket a lépéseket.
- **A Store-os verzióból a rendes verzióba, ugyanazon a számítógépen:** előbb zárja be a Store-os verziót (az értesítési területről is). Aztán a rendes verzióban válassza a **Fájl > Exportálás/importálás > Biztonsági mentés importálása...** parancsot és az **A Rookparcel Microsoft Store-verziója ezen a számítógépen** lehetőséget. Zip nem kell: a Rookparcel közvetlenül olvassa a Store-os verzió fájljait, és nem módosítja őket. Ha a Store-os verziónak több profilja van, válassza ki a **Profil**t.
- **A Store-os verzióból másik számítógépre:** exportáljon zipet a fentiek szerint.

Válassza az **A profil lecserélése vele** lehetőséget, hogy az egyik verzió a másik másolata legyen, vagy az **A torrentek hozzáadása a listához** lehetőséget, hogy megtartsa a verzió saját beállításait.

## Amihez még nincs mentés

A webes felületnek és a `rookparcel-nox`-nak még nincs exportálása és importálása. Ezekhez másolja a beállítási mappát ([Hol tárolja a Rookparcel a fájljait](Hol-tárolja-a-Rookparcel-a-fájljait)).

## Más rendszereken

A menü ugyanaz a GTK-s ablakban (Linux és a BSD-k) és a macOS-alkalmazásban: **Fájl > Exportálás/importálás**. A varázslók és párbeszédablakok az egyes rendszerek megjelenését követik.
