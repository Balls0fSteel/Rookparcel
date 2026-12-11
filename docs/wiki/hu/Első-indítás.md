*Ez az angol nyelvű [First start and the Setup Guide](First-start-and-the-Setup-Guide) oldal magyar fordítása. Eltérés esetén az angol oldal az irányadó.*

# Első indítás és a beállítási útmutató

Ez az oldal azt írja le, mi történik a Rookparcel első indításakor: a beállítási útmutatót, egy rövid, öt kérdéses ablakot, azt, hogy az egyes válaszok mit állítanak be, és hogyan nyithatja meg újra az útmutatót később.

*Új az 1.1.62-ben.* Az 1.1.40-ig nincs útmutató: a Rookparcel az alapértelmezett beállításaival nyílik meg, és minden, amit alább leírunk, a **Beállítások > Tulajdonságok** oldalon állítható.

## Mikor nyílik meg az útmutató

A beállítási útmutató a Rookparcel első indításakor magától megnyílik: amikor a beállításfájlban még nincs semmilyen beállítás. Ez egy új telepítésnél, egy új hordozható mappánál és minden új [profilnál](Profilok) így van. A főablak előtt nyílik meg, így semmi sem kezd letöltődni, mielőtt válaszolt volna. Egy meglévő, de nem olvasható beállításfájl nem számít első indításnak.

Magától nem nyílik meg annak, aki már használt egy régebbi verziót: a beállítások megvannak. Ilyenkor a menüből nyissa meg (lásd alább).

![A beállítási útmutató első oldala](images/setup-guide.png)

## Mozgás az útmutatóban

Minden oldalon van egy cím, fölötte az „1/5. lépés” felirat, egy rövid szöveg és a hozzá tartozó beállítások. A gombok:

| Gomb | Mit csinál |
|---|---|
| **< Vissza** | az előző oldal |
| **Tovább >** | a következő oldal |
| **Befejezés** | elmenti a válaszait, és bezárja az útmutatót |
| **Kihagyás** | bezárja az útmutatót, és a beállításokat úgy hagyja, ahogy vannak. Az <kbd>Esc</kbd> és az ablak bezárás gombja ugyanezt teszi |

A **Befejezés** gombig semmi sem mentődik el, és a **Befejezés** csak azokat a válaszokat módosítja, amelyeket Ön megváltoztatott. Ha az egeret egy beállítás fölé viszi, megjelenik a súgója; a súgó a beállítások alatt is látszik.

A **Befejezés** vagy a **Kihagyás** után az útmutató magától többé nem nyílik meg.

## 1. oldal: Hová kerülnek a letöltések

Válassza ki azt a mappát, ahová az új letöltések mentődnek.

| Beállítás | Jelentése |
|---|---|
| **Új letöltések helye:** | az új letöltések mappája. Alapértelmezés szerint a Letöltések mappa; hordozható mappában a benne lévő `Downloads` mappa |
| **Kész letöltések áthelyezése ide:** | ha be van jelölve, a befejezett letöltések maguktól átkerülnek a mellette megadott mappába, például egy gyors lemezről egy nagyra |

A **Beállítások > Tulajdonságok > Mappák** oldalon további mappabeállítások vannak. Lásd: [Lemez és tárolás](Lemez-és-tárolás).

## 2. oldal: Az Ön routere

A peerekkel létesített minden kapcsolat egy helyet foglal a router kapcsolati táblájában. A régebbi routerek és az internetszolgáltatók alapdobozai kis táblával rendelkeznek; ha az megtelik, a router eldobja a kapcsolatokat, lelassítja az egész háztartás hálózatát, vagy újraindul.

**Milyen routere van?**

- **Modern (kb. 2015 után vásárolt), vagy nem tudom:** a Rookparcel szokásos kapcsolatszámai.
- **Régebbi, vagy az internetszolgáltató alapdoboza:** kevesebb kapcsolat: összesen 100, torrentenként 40, és másodpercenként 8 új.

A régebbi routerre vonatkozó válasz kiindulópont. Ezeket a számokat később módosíthatja a **Beállítások > Tulajdonságok > Sávszélesség** és a **Haladó** oldalon. Ha később a modern választ adja, a szokásos számok visszakerülnek.

Ugyanezen az oldalon található az **Alacsony ping megtartása (a sebességek automatikus korlátozása)** beállítás. Jelölje be, ha játszik vagy hívásokat bonyolít, miközben a Rookparcel fut: lent tartja a sebességeket, amíg a vonala foglalt. Lásd: [Alacsony ping](Alacsony-ping). A **Beállítások > Tulajdonságok > Játék** oldalon is megtalálható.

## 3. oldal: Az Ön kapcsolata

*Új az 1.2.93-ban.* A Rookparcel két átvitelen, TCP-n és uTP-n éri el a peereket. Az uTP magától utat enged, amikor a böngészésnek, a hívásoknak vagy a játékoknak szüksége van a vonalra; a TCP a nagyon gyors vonalakból hozza ki a legtöbbet.

**Milyen kapcsolat ez?**

- **Otthoni, irodai vagy mobil (4G/5G): uTP és TCP:** mindkét átvitel, ahogy eddig.
- **Legalább 1 Gbit/s-os optika vagy szerver: csak TCP:** az uTP mindkét irányban kikapcsol.

Amit mértünk (két gép, egy letöltés, egy kapcsolat; lásd: [uTP-mérések](https://github.com/Balls0fSteel/Rookparcel/blob/main/tools/utp-test/README.md)):

| Vonal | uTP | TCP |
|---|---|---|
| otthoni vonal a routere mögött, 55 ms távolságban | 79-80 MB/s | 61-69 MB/s |
| szerverek Németországban és Finnországban, 24-36 ms | 45-100 MB/s | 64-121 MB/s |
| egymástól 0,44 ms-ra lévő szerverek, 10 Gbit/s | 177-182 MB/s | 300-307 MB/s |
| útvonal, amely a csomagjai 0,1 %-át elveszíti | 1,7 MB/s | 13 MB/s |

Amiről az egyes választások lemondanak:

- **uTP és TCP:** a nagyon gyors vonalakon és a csomagokat vesztő vonalakon, amilyenek egyes mobil- és Wi-Fi-kapcsolatok, az uTP lassabb a TCP-nél. Ha egy ilyen vonalon a letöltések lassúak maradnak, próbálja ki a csak TCP-t.
- **Csak TCP:** a torrentek többé nem engednek maguktól utat az Ön egyéb forgalmának. Ezt helyette egy sebességkorlát vagy a **Beállítások > Tulajdonságok > Játék** oldal **Alacsony ping megtartása** beállítása végzi. A csak uTP-t elfogadó peerek nem tudnak csatlakozni.

A **Beállítások > Tulajdonságok > BitTorrent > uTP bekapcsolása** később módosítja ezt: kikapcsolva csak TCP.

## 4. oldal: Az Ön lemezei

Az **Okos lemez I/O használata** reszponzívan tartja a számítógépet, miközben a Rookparcel olvas és ír:

- az ellenőrzések a rendszer háttérlemez-prioritásával futnak;
- minden meghajtó a típusához van hangolva (SSD, merevlemez, hálózati megosztás);
- az átvitelek lelassulnak, amíg egy lemez lassan válaszol.

A meghajtónkénti hangolás és az 1.3.15 óta a lemez tempójához igazodó letöltés kezdettől be van kapcsolva. A jelölőnégyzet a kíméletes ellenőrzéseket és a feltöltések lassítását adja hozzá, amíg egy lemez foglalt. Az ellenőrzések tovább tartanak, amíg valami más is használja a lemezt. A **Beállítások > Tulajdonságok > Játék** oldal mindegyik részt külön állítja. Lásd: [Lemez és tárolás](Lemez-és-tárolás).

*Új az 1.3.16-ban:* a **Letöltés sorrendben, amíg a lemez túl lassú** ugyanezen az oldalon külön négyzet, kezdetben kikapcsolva. Jelölje be, ha memóriakártyára, USB-kulcsra vagy merevlemezre tölt le: amíg a lemez nem bírja a tempót, a darabok nagyjából sorrendben érkeznek, amit az ilyen lemezek sokkal gyorsabban írnak. Lásd: [Lemez és tárolás](Lemez-és-tárolás#ha-a-lemez-foglalt).

## 5. oldal: Ez a számítógép

A Rookparcel elindulhat, amikor bejelentkezik, és megnyithatja a `.torrent` fájlokat és a `magnet:` hivatkozásokat a böngészőből és a fájlkezelőből.

| Beállítás | Jelentése |
|---|---|
| **Rookparcel indítása a rendszerrel** | bejelentkezéskor elindítja a Rookparcelt |
| **Társítás a .torrent fájlokkal** | egy `.torrent` fájlra duplán kattintva az a Rookparcelben nyílik meg |
| **Társítás a magnet: hivatkozásokkal** | a böngészőben egy `magnet:` hivatkozásra kattintva az a Rookparcelben nyílik meg |

A **Beállítások > Tulajdonságok > Általános** oldalon ezeket később módosíthatja. Lásd: [Tálca, értesítések és indítás](Tálca-értesítések-és-indítás).

Ez az oldal kimarad, ahol nem értelmezhető:

- **A Windows-telepítő** már rákérdezett a társításokra, ezért egy telepített példány az első indításkor négy oldalt mutat. Az oldal ott van, ha az útmutatót a menüből nyitja meg.
- **Egy távoli `rookparcel-nox`-hoz csatlakozott ablak** négy oldalt mutat, ha az útmutatót a menüből nyitja meg.
- **A Flatpak** csak az indítás jelölőnégyzetét mutatja: az asztali környezet dönti el, melyik program nyitja meg a `.torrent` fájlokat és a `magnet:` hivatkozásokat. Ugyanez a helyzet a macOS-en, ahol a Rookparcel nem tudja maga beállítani a társításokat (nevesített profil, vagy a `Rookparcel.app`-on kívüli puszta bináris fájl).

## Az útmutató újbóli megnyitása

Válassza a **Beállítások > Beállítási útmutató** parancsot, vagy nyomja meg a <kbd>Ctrl</kbd>+<kbd>G</kbd> billentyűkombinációt. Az útmutató a jelenlegi beállításait mutatja, és a **Befejezés** azokat a válaszokat alkalmazza, amelyeket módosított, ahogy az **OK** a Tulajdonságok ablakban.

## GTK és a webes felület

- A GTK-s változat (Linux, BSD-k) ugyanezt az útmutatót ugyanezekkel az oldalakkal mutatja minden profil első indításakor, és a **Beállítások > Beállítási útmutató** alatt (<kbd>Ctrl</kbd>+<kbd>G</kbd>).
- A macOS-es alkalmazásban is megvan, a **Rookparcel > Beállítási útmutató** alatt (<kbd>⌘</kbd>+<kbd>G</kbd>).
- A `rookparcel-nox`-nak és a webes felületnek nincs útmutatója. Állítsa be őket a webes felület Tulajdonságok oldalán: lásd: [Webes felület](Webes-felület) és [A rookparcel-nox futtatása](A-rookparcel-nox-futtatása).

## Az útmutató után

Megnyílik a főablak. A következő lépések:

- [Torrentek hozzáadása](Torrentek-hozzáadása)
- [A főablak](A-főablak)
- [Kapcsolat, portok és tűzfal](Kapcsolat-portok-és-tűzfal), ha a letöltések lassúak maradnak
- [A beállítások leírása](A-beállítások-leírása), az összes többi beállításhoz
