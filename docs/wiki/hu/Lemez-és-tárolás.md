# Lemez és tárolás

*Ez a [Disk and storage](Disk-and-storage) oldal magyar fordítása. Eltérés esetén az angol oldal az irányadó.*

Ez az oldal azt mutatja be, hová teszi a Rookparcel a letöltéseket és hogyan helyezi át őket, valamint hogyan bánik a lemezekkel: az okos lemez I/O-val (kíméletes ellenőrzések, hangolás a meghajtó típusa szerint, lassítás, amíg a lemez foglalt) és a lemezolvasási gyorsítótárral.

## Hová kerülnek a letöltések

A **Beállítások > Tulajdonságok > Mappák** oldalon, **A letöltött fájlok helye** alatt:

| Beállítás | Jelentés |
|---|---|
| **Új letöltések helye:** | A mappa, ahová az új torrentek kerülnek, hacsak az Új torrent hozzáadása ablakban nem választ másikat. |
| **Kész letöltések áthelyezése ide:** | Amikor egy torrent letöltése befejeződik, a fájljai az alatta megadott mappába kerülnek, és a torrent onnan folytatja a megosztást. |
| **A torrent címkéjének hozzáfűzése** | Az előző négyzet mellett: a címkével rendelkező kész torrent a címkéről elnevezett mappába kerül, a kész letöltések mappáján belül. |
| **Csak az alapértelmezett letöltési mappából helyezze át** | Csak az új letöltések mappájába mentett torrenteket helyezi át; a máshová mentett torrentek a helyükön maradnak. Alapértelmezés szerint be van kapcsolva. |

A Beállítási útmutató az első indításkor kéri a letöltési mappát: lásd [Első indítás](Első-indítás).

Ugyanezen az oldalon a .torrent fájlok másolatainak tárolása és a figyelt mappából való betöltés is megadható (**A .torrent fájlok helye**): lásd [Torrentek hozzáadása](Torrentek-hozzáadása).

### Kész letöltések áthelyezése

1. Jelölje be a **Kész letöltések áthelyezése ide:** négyzetet, és válassza ki a mappát.
2. Jelölje be **A torrent címkéjének hozzáfűzése** négyzetet, ha címkék szerint rendez, például a „Filmek” címkéjű torrentek a `D:\Done\Movies` mappába kerüljenek. A címke nélküli torrent közvetlenül a mappába kerül.
3. Döntsön a **Csak az alapértelmezett letöltési mappából helyezze át** négyzetről (lásd fent).
4. Kattintson az **OK** gombra.

A mostantól befejeződő torrentekre vonatkozik; a korábban befejezettek a helyükön maradnak. Amíg egy torrent fájljait áthelyezik, az állapota **Áthelyezés**, a **Napló** pedig azt írja: „a kész letöltés áthelyezése ide: ...”. A befejezéskor érvényes címke számít, ezért a címkéket a letöltés befejeződése előtt állítsa be.

### Torrent áthelyezése kézzel

Kattintson jobb gombbal a torrentekre, és válassza a **Haladó > Letöltési hely megadása...** parancsot, hogy kiválasszon egy mappát, és a fájljaikat oda helyezze. Az ugyanolyan nevű, már ott lévő fájlokat felülírja. A tétel szürke, amíg a torrent áthelyezése már folyamatban van. A torrent egyetlen fájlja a Fájlok lap **Áthelyezés...** parancsával helyezhető át: lásd [Torrent-részletek és fájlok](Torrent-részletek-és-fájlok).

### Kilépés fájlok áthelyezése közben

Ha kilép, miközben fájlokat helyeznek át, a záródó ablak megvárja az áthelyezéseket, a haladásukkal együtt, mert félúton megállva egy torrent fél részben az egyik, fél részben a másik mappában maradhatna. A **Kilépés most** előbb rákérdez, és megmondja, mit vonna vissza: a torrent fájljai a régi mappában maradnak, az új helyre már átmásolt részek törlődnek, és később újra áthelyezheti.

### Befejezetlen fájlok és a .!ut

*Új az 1.2.63-ban.* Ha a **Beállítások > Tulajdonságok > Általános > .!ut hozzáfűzése a befejezetlen fájlokhoz** be van jelölve (a **Letöltéskor** alatt, alapértelmezés szerint ki van kapcsolva), a még letöltés alatt álló fájl a neve után `.!ut` kiterjesztéssel tárolódik, például `film.mkv.!ut`. Amint a fájl teljesen letöltődött és átment az ellenőrzésen, megkapja a szokásos nevét, miközben a torrent többi része tovább tölt.

- **Miért:** a médialejátszók, a fájlfigyelők és a [Sonarr és Radarr](Sonarr-Radarr-és-Prowlarr) csak akkor látnak egy fájlt a valódi nevén, ha az kész, így semmi sem nyit meg vagy importál félig kész fájlt. A µTorrent is így nevezi el a befejezetlen fájlokat.
- **Be- vagy kikapcsolás:** a futó torrentek fájljait azonnal átnevezi, a leállított torrentekét pedig a következő indításukkor.
- **Mi nem kapja soha:** az üres fájlok, egyes torrentek kitöltő fájljai, az a fájl, amelynek a neve a toldalékkal túl hosszú lenne, és az a fájl, amelynek a toldalékos neve ugyanannak a torrentnek egy másik fájlja vagy mappája (olyan torrent, amelyben egyaránt van `x` és `x.!ut`): ez megtartja a sima nevét. A Fájlok lapon átnevezett fájl az új neve után kapja a `.!ut` toldalékot.
- **Fájlok lap:** a **Megnyitás** és a **Mappa megnyitása** a fájlt a `.!ut` nevén találja meg. A webes felület és az API a sima neveket mutatja.
- **Az a fájl, amelyet egy másik program megnyitva tart** (Windowson például egy lejátszó, amely nem osztja meg), addig megtartja a mostani nevét, amíg át nem nevezhető. A Napló ezt egyszer kiírja, a Rookparcel pedig körülbelül 30 másodpercenként, valamint a következő indításkor újra próbálkozik. A torrent eközben tovább működik.
- **Meglévő fájlt soha nem ír felül.** Ha a mappában `film.mkv` és `film.mkv.!ut` is van, a kész fájl `film.mkv.!ut` marad. A Napló ezt egyszer kiírja. Távolítsa el a másik fájlt, majd szüneteltesse és folytassa a torrentet, hogy átnevezze.
- **Áthelyezés...** a Fájlok lapon egy még le nem töltött fájlnál azt a fájlt veszi át, amelyre mutat, azon a néven, amelyen ott van: `film.mkv`, `film.mkv.!ut` vagy `film.mkv.!qB`. Futtasson **Kényszerített ellenőrzés** parancsot, hogy a darabjait megszámolja.
- **Letöltési hely megadása** felülírja az új mappában az ugyanolyan nevű fájlt, az ott lévő `film.mkv`-t is, ha az áthelyezett fájl még `film.mkv.!ut`. A még le nem töltött fájlt az új mappából veszi át, bármelyik néven is van ott.

**µTorrentből vagy qBittorrentből érkezve.** Akár be van jelölve a négyzet, akár nem, a várt néven hiányzó fájlt a `.!ut` (a µTorrent toldaléka) és a `.!qB` (a qBittorrent „Append .!qB extension to incomplete files” beállítása) névvel is megkeresi. Az [importált](Importálás-uTorrentből-és-qBittorrentből) vagy a **Mentés ide** mezőben a régi mappájával újra hozzáadott torrent ezért a részleges fájljaiból folytatódik, ahelyett hogy elölről kezdené. Ezeket utána átnevezi arra a névre, amelyet a Rookparcel ad nekik: a `.!ut` névre, amíg befejezetlenek és a négyzet be van jelölve, egyébként a sima névre. A qBittorrent külön mappájában a befejezetlen fájlok, valamint a `.unwanted` mappák között nem keres.

Az **Eltávolítás és > Adatok törlése** a `.!ut` vagy `.!qB` fájlt csak akkor törli, ha az ennek a torrentnek az adatait tartalmazza: a Rookparcel írt bele, vagy a benne lévő darabok átmentek az ellenőrzésen (vagy a Rookparcel a [Hely előzetes lefoglalása minden fájlnak](#fájlok-előzetes-lefoglalása) beállítással hozta létre). Az ilyen nevű részleges fájlt, amelyhez a torrent soha nem nyúlt (másik programé, vagy felvett, de még nem ellenőrzött), megtartja, és a Napló megnevezi.

### Fájlok előzetes lefoglalása

*Új az 1.2.141-ben.* Ha a **Beállítások > Tulajdonságok > Általános > Hely előzetes lefoglalása minden fájlnak** be van jelölve (a **Letöltéskor** alatt, alapértelmezés szerint ki van kapcsolva), a Rookparcel minden fájlt a teljes méretében hoz létre, lefoglalt lemezhellyel, még mielőtt bármi letöltődne belőle: a torrent kért fájljait az induláskor, a **Ne töltse le** értékről más prioritásra állított fájlt pedig azonnal.

- **Mit nyer vele:** a letöltés, amely nem fér el, az elején leáll egy hibával, amely megnevezi a fájlt és azt, hogy „No space left on device”, nem a vége felé, és a fájlrendszer kevés töredékben tarthatja a fájlokat. A merevlemez gyorsabban olvassa vissza az ilyen fájlt; az SSD ezzel nem nyer semmit. Egy tesztlemezen egy véletlen sorrendben darabonként letöltött 4 GB-os fájl a négyzet nélkül 56–123 töredékből állt, vele 3-ból. USB-s merevlemezről visszaolvasva az így írt 2 GB-os fájlok XFS-en kb. 2000 töredékben 26 mp-ig tartottak, a négyzettel 13 mp-ig, ext4-en pedig 14,7 mp-ig a 13,5 mp-cel szemben, mert az ext4 magától is kevesebb töredékben tartja őket.
- **Mibe kerül:** a hely lefoglalásához semmi nem íródik ki, így a torrent indítása nem tart tovább. A rendszer által mutatott szabad hely azonnal a torrent teljes méretével csökken.
- **Érintetlenül marad:** a lemezen már meglévő fájlok (részben letöltöttek, vagy másik programtól átvettek) és a **Ne töltse le** értékű fájlok. Az üres fájlok és a kitöltő fájlok nem foglalnak helyet. Az a fájl, amelyet a létrehozása után állít **Ne töltse le** értékre, megtartja a teljes méretét.
- **Bejelölt .!ut hozzáfűzése a befejezetlen fájlokhoz esetén** a fájlok a `.!ut` nevükön jönnek létre. Az a fájl, amely kész volt, de eltűnt (például a Sonarr elmozgatta), ehelyett letöltés közben jön létre, így nem jelenik meg teljes méretű üres fájl a valódi nevén.
- **A Torrent hozzáadása ablakára váró mágneslink** (az ablak a metaadatok megérkezése után jelenik meg) semmit nem foglal le, amíg az ablakra nem válaszolnak, mert az megváltoztathatja a mappát; a fájljai akkor kapják meg a helyüket, amikor az első adataik megérkeznek.
- **Linux és macOS:** a fájlrendszer saját hívása foglalja le a helyet (`fallocate` Linuxon, `F_PREALLOCATE` macOS-en). Egyes fájlrendszereknek nincs ilyen hívásuk, mások elfogadják, de a fájlokat így is teleírják nullákkal: az NTFS-, FAT- és exFAT-meghajtók (egy pendrive, a Windowsszal közös lemez) és az SMB-megosztások, macOS-en pedig minden, ami nem APFS vagy Mac OS kiterjesztett (Linuxon mérve: egy NTFS-meghajtón egy lefoglalt 3 GB-os fájl vége közelébe írás 8,6 mp-ig tartott, amíg az NTFS kitöltötte az előtte lévő részt). Ott a Rookparcel nem foglal le semmit: a **Napló** ellenőrzésenként egyszer kiírja, hogy a mentési mappa fájlrendszere nem tud helyet lefoglalni a fájlokba írás nélkül, és a fájlok letöltés közben jönnek létre, mint kikapcsolt négyzetnél. A másolás-íráskor (copy-on-write) fájlrendszereken (Btrfs, ZFS, APFS) a fájlrendszeren múlik, mennyire tartja a lefoglalás kevés töredékben a fájlt.
- **Windows: nem elérhető**, és a négyzet szürke. A Windows nem ad egy átlagos programnak olyan hívást, amely helyet foglal annak kiírása nélkül: a Rookparcel csak úgy tudná, hogy előbb minden fájlt teleír nullákkal, ami mindent kétszer ír ki, és minden torrentet várakoztat a letöltés előtt (mérve: kb. fél perc 4 GB-onként egy USB-s merevlemezen). A Rookparcel ehelyett ritka (sparse) fájlként jelöli meg a fájljait, így a fájl vége közelébe írás sosem készteti az NTFS-t arra, hogy az előtte lévő részt nullákkal töltse ki.
- **FreeBSD: szintén nem elérhető**, és a négyzet szürke: a hívása UFS-lemezeken nullákkal tölti fel a fájlt, ugyanannyiba kerül, mint Windowson, ZFS-en pedig nincs ilyen.
- **Egy másik számítógépen futó Rookparcelre nyíló ablak** (lásd [Távvezérlés](Távvezérlés)) a négyzetet úgy mutatja bejelölve vagy nem, ahogy ott be van állítva, és Windowson be tudja kapcsolni egy Linux vagy macOS gazdán.
- Egy olyan torrent **Kényszerített ellenőrzés** parancsa, amelynek a fájljai előre le vannak foglalva, minden fájlt teljes egészében beolvas, mivel az összes fájl ott van a teljes méretében, ezért addig tart, mint egy kész letöltés ellenőrzése. Egy ilyen torrent másik meghajtóra költöztetése is minden fájlt teljes egészében átmásol.

## Ha egy meghajtó vagy megosztás hiányzik

*Új az 1.2.76-ban.* Ha egy olyan torrent, amelynek már le volt töltve adata, indításkor egyetlen fájlját sem találja, vagy a mentési mappája eltűnt (kihúzott USB-lemez, nem elérhető hálózati megosztás vagy csatolás, még nem kész meghajtóbetűjel), a Rookparcel nem tölti le újra az adatokat. A torrent hibával leáll, amely a hiányzó útvonallal kezdődik, és ezt mondja: **files missing (the drive, share or folder is not available)**, a meglévő darabjait pedig megtartja. A Rookparcel 30 másodpercenként újra megnézi, és amint a mappa visszatér, a torrent magától elindul, és a fájlok újraellenőrzése nélkül folytatja. Ugyanez történik, ha a meghajtó letöltés közben tűnik el. A Rookparcel közbeni bezárása nem változtat semmit: a következő indításkor a torrentet ismét hiányzónak vagy visszatértnek találja. A visszatartott torrenten a **Start** azonnal újrapróbálja, és ha a fájlok még mindig hiányoznak, újra visszatartják. A visszatartott torrent hibás, ezért az [Automatikus leállítás](Automatikus-leállítás) nem vár rá.

Ha egy torrentnek csak néhány fájlja tűnt el (kézzel vagy vírusirtó törölte), csak a darabjaik töltődnek le újra. Ha egy torrent teljes mappáját kézzel törli, a torrentet ugyanúgy visszatartja. Ha le akar mondani a visszatartott torrent régi adatairól és újra le akarja tölteni, vagy el akarja fogadni, ami most a lemezen van, használja a **Kényszerített ellenőrzés** parancsot: ez ellenőrzi a meglévő fájlokat, és letölti a többit.

## 4 GB-nál nagyobb fájlok FAT32 meghajtón

*Új az 1.3.14-ben.* A memóriakártyák és az USB-kulcsok gyakran FAT32 formázásúak, ez pedig nem tud 4 GB-os vagy nagyobb fájlt tárolni. A Rookparcel ezt most a letöltés előtt ellenőrzi: az a torrent, amelyben ilyen fájl van, és FAT32 meghajtóra menti, hibával leáll, amely megnevezi a fájlt, és azt mondja, hogy **túl nagy ehhez a meghajtóhoz** (*too large for this drive*). A meghajtón semmi sem jön létre. Ugyanez történik, ha egy ilyen fájlt a **Ne töltse le** értékről letöltésre állít, és a FAT32 meghajtóra való áthelyezés (kézzel vagy a **Kész letöltések áthelyezése ide:** beállítással) semmit sem helyez át.

A letöltéshez válasszon mappát egy másik meghajtón, állítsa a nagy fájlt **Ne töltse le** értékre, vagy formázza a meghajtót exFAT-ra (a formázás törli), majd kattintson az **Indítás** gombra. Az exFAT-nak és a többi szokásos fájlrendszernek nincs ilyen korlátja.

## Okos lemez I/O

Az okos lemez I/O reagálóképesen tartja a számítógépet, amíg a Rookparcel olvas és ír. A beállításai a **Beállítások > Tulajdonságok > Játék** oldalon vannak (a Haladó fölötti oldal az oldallistában).

A Beállítási útmutató **Okos lemez I/O használata** négyzete mind a négy részt együtt kapcsolja be vagy ki. A meghajtónkénti hangolás és az 1.3.15 óta a lemez tempójához igazodó letöltés kezdettől be van kapcsolva; a négyzet hozzáadja a kíméletes ellenőrzéseket és a feltöltések lassítását, amíg a lemez foglalt. *A Beállítási útmutató az 1.1.62-ben új. A beállítások az 1.1.40 óta megvannak; az 1.2.79 óta a Játék oldalon vannak, és a kíméletes ellenőrzés kezdetben ki van kapcsolva.*

### Ellenőrzés

Az ellenőrzés (például a **Kényszerített ellenőrzés** után) minden darabot beolvas a lemezről, és összeveti a torrenttel. Az **Ellenőrzés** alatt:

| Beállítás | Jelentés | Alapérték |
|---|---|---|
| **Kíméletes torrentellenőrzés (alacsony prioritás, elsőbbség a többi programnak)** | A rendszer háttérlemez-prioritásán ellenőriz, békén hagyja a többi program gyorsítótárazott fájljait, és szünetel, amíg az olvasás a szokásosnál lassabb, így a számítógép reagálóképes marad. Az ellenőrzések tovább tartanak, amíg a lemez foglalt. | Ki |
| **Ellenőrzés korlátozása (MB/s):** | Korlátozza az egyes ellenőrzések olvasási sebességét, olyan lemezhez, amely a kíméletes ellenőrzés mellett is lemarad. Itt 1 MB 1 000 000 bájt. | Ki, 100 |
| **Egyszerre ellenőrzött meghajtók (meghajtónként egy torrent):** | Hány meghajtót ellenőriz egyszerre, meghajtónként egy torrentet; az ugyanazon a meghajtón lévő torrentek a sorukra várnak. 1-től 8-ig. | 4 |

A különböző meghajtókon lévő torrentek ellenőrzése egymás mellett fut; az egy meghajtón lévő két torrentet egymás után ellenőrzi, így a meghajtó nem ugrál közöttük. Az állapot **Ellenőrzésre vár** a sorára váró torrentnél, majd **Ellenőrzés** a százalékkal. *A várakozó állapot az 1.2.76-ban új; korábban a várakozó ellenőrzés „Ellenőrzés 0,0 %” állapotot mutatott.* A **Kényszerített ellenőrzés** paranccsal kért ellenőrzés nem vár szabad helyre a torrentek várólistájában ([Várólista és seedelés](Várólista-és-seedelés)).

*Új az 1.2.76-ban.* Az a fájl, amely létezik, de nem olvasható (másik program tartja, vagy nincs hozzá jogosultsága), fájlhibával állítja meg az ellenőrzést, ahelyett hogy a darabjait hiányzónak számítaná és újra letöltené. Az a fájl, amely egyáltalán nincs ott, továbbra is csak a saját darabjait veszíti el.

### Meghajtók

| Beállítás | Jelentés | Alapérték |
|---|---|---|
| **Hangolás a meghajtó típusához (SSD, merevlemez, hálózat)** | Felismeri, hogy az egyes mentési mappák SSD-n, merevlemezen, cserélhető meghajtón vagy hálózati megosztáson vannak-e. A merevlemez vagy cserélhető meghajtó ezután egyszerre legfeljebb két lemezmunkát kap, a hálózati kiszolgáló négyet, hogy ne kalapáljanak. | Be |

A Napló kiírja az indításkor talált meghajtókat, például „Disk I/O: drive D: (HDD, SATA)” formában. Az USB-hidak, a RAID-vezérlők és a virtuális gépek gyakran rossz típust jelentenek.

**Téves találgatás kijavítása.** Használja a `drive_overrides` beállítást a **Beállítások > Tulajdonságok > Haladó** oldalon: vesszővel elválasztott `útvonal=típus` párok, a típus `ssd`, `hdd`, `network` vagy `removable`, például `D:/=hdd, E:/=removable`. A leghosszabb egyező útvonal nyer.

1. Nyissa meg a **Haladó** oldalt, és írja be a `drive_overrides` szót a **Szűrő:** mezőbe.
2. Jelölje ki a sort, írja be a párokat az **Érték:** mezőbe, és kattintson a **Beállítás** gombra.
3. Kattintson az **OK** vagy az **Alkalmaz** gombra.

![Tulajdonságok, Haladó oldal](images/prefs-advanced.png)

### Ha a lemez foglalt

A **Ha a lemez foglalt** alatt:

| Beállítás | Jelentés |
|---|---|
| **Letöltések lassítása (lemezírások)** | *Az 1.3.15 óta alapértelmezés szerint be van kapcsolva, és másképp működik.* A letöltés ahhoz igazodik, amit az egyes meghajtók ténylegesen kiírnak. A Rookparcel nagyjából egy másodpercnyi írásnyi adagokban adja át az adatot a meghajtónak, és mindegyiket megvárja, ahelyett hogy gigabájtok gyűlnének fel a memóriában. Amíg egy meghajtó lemarad (memóriakártya, USB-kulcs, foglalt merevlemez), a letöltés kicsivel a meghajtó által bírt sebesség alá korlátozódik. A lépést tartó meghajtót soha nem korlátozza. Az 1.3.15 előtt (alapértelmezés szerint kikapcsolva) az egyes írások idejéhez igazodott, ezt viszont egy memóriakártya csak akkor mutatja, amikor percekre megáll. |
| **Letöltés sorrendben, amíg a lemez túl lassú** | *Új az 1.3.16-ban*, alapértelmezés szerint ki van kapcsolva, a fenti négyzet alatt. Amíg egy meghajtó nem bírja a tempót, és miatta lassul a letöltés, az oda mentett torrentek nagyjából sorrendben töltik le a darabjaikat: először minden torrent következő 128 MB-ját, ezeken belül a legritkábbakat elsőként, aztán a többit sorban. Egy memóriakártya vagy USB-kulcs így sokkal gyorsabban ír (SD-kártyán mérve: 1 GB 52–59 s alatt egy 40 MB/s-os vonalon, szemben a csak lassítással mért 70 s-mal és az 1.3.15 előtti 96 s-mal), a merevlemez pedig kevesebbet keres. A raj valamivel később kapja meg Öntől a ritka darabokat, de csak amíg a lemez a szűk keresztmetszet. A torrent menü **Letöltés sorrendben** parancsával sorrendre állított torrent megtartja ezt a sorrendet. |
| **Feltöltések lassítása (lemezolvasások)** | Alapértelmezés szerint ki van kapcsolva. Amíg egy meghajtó az olvasásokra észrevehetően lassabban válaszol a szokásosnál, lépésenként felezi a feltöltési sebességet, de 50 kB/s alá soha, és újra növekedni hagyja, amint a lemez megnyugszik. A megosztás ilyenkor kevesebbet tölt fel, ami az arányt számon tartó trackereknél számít. |

Soha nem emelik meg az Ön saját korlátait. A lassítás irányonként egyetlen korlát, amelyen az [Alacsony ping](Alacsony-ping) is osztozik: az alacsonyabb korlát nyer. Amíg egy irányt visszatart, az állapotsor „(auto ...)” formában mutatja, a Naplóban pedig van róla egy sor.

## Lemezgyorsítótár és fájlok

A **Beállítások > Tulajdonságok > Haladó > Lemezgyorsítótár** oldalon van az olvasási gyorsítótár és a lemezsor. A legtöbb felhasználónak soha nem kell módosítania őket.

A **Lemezolvasási gyorsítótár** alatt:

| Beállítás | Jelentés | Alapérték |
|---|---|---|
| **Lemezolvasások gyorsítótárazása** | A nemrég olvasott darabokat a memóriában tartja, a peerek által kért blokkot a szomszédaival együtt olvassa, ami megosztáskor lemezkereséseket takarít meg. | Be |
| **Automatikus gyorsítótárméret felülbírálása (MB):** | A mellette megadott méretet használja az automatikus 32 MB helyett. Nagyobb gyorsítótár segíthet a forgalmas megosztásnál, a memória terhére. | Ki |
| **Ennél régebben nem használt blokkok eltávolítása (másodperc):** | Eldobja azokat a gyorsítótárazott blokkokat, amelyeket ennyi ideje egy peer sem kért. Kikapcsolva, addig maradnak, amíg újabb blokkok ki nem szorítják őket. | Be, 300 |

**Írási gyorsítótár** (1.2.131-től). A letöltéseknek saját írási gyorsítótáruk van: egy rész blokkjai a memóriában maradnak, amíg a rész teljes nem lesz, aztán együtt íródnak ki. Így egy lassan letöltött fájl nem szóródik szét a merevlemezen, és később gyorsabban olvasható vissza: egy USB-s merevlemezen 5 MB/s-nál a fájl nagyjából harmadával kevesebb darabból állt, és kb. 10%-kal gyorsabban olvasható vissza. Teljes sebességnél nincs mérhető különbség, SSD-n pedig nem hoz semmit, csak a memóriát foglalja. A Rookparcel mindenképp a rendszer gyorsítótárán keresztül ír.

Az 1.2.137-tól a Lemezgyorsítótár lapon jelölőnégyzete is van, **Lemezírások gyorsítótárazása** (ugyanaz, mint a lenti `use_write_cache`). A méretét csak a **Haladó** táblázatban lehet állítani (írja a **Szűrő:** mezőbe: `write_cache`):

| Beállítás | Jelentés | Alapérték |
|---|---|---|
| `use_write_cache` | Be- vagy kikapcsolja az írási gyorsítótárat. | true |
| `write_cache_size` | A mérete 16 KiB-os blokkokban, az összes lemezszálon közösen. A -1 automatikus, 4096 blokk (64 MB); a 0 kikapcsolja; a 16384 256 MB; legfeljebb 262144 (4 GB). | -1 |

- **Ha megtelik**, a legtöbbet foglaló részek íródnak ki először, befejezetlenül is: ezek a részek ilyenkor úgy íródnak ki, mint gyorsítótár nélkül. A letöltéshez túl kicsi gyorsítótár tehát nem árt, csak kevésbé segít.
- **Növelje**, ha merevlemezre tölt, gyakran vannak nagy részekből (8 vagy 16 MB) álló, sok peeres torrentjei, és van szabad memóriája: 30 peer, amelyek mind más 16 MB-os részt töltenek, kb. 480 MB-ot igényel, hogy minden rész egyben maradjon. Azt, hogy ez mennyit hoz, még senki nem mérte meg.
- **Csökkentse vagy kapcsolja ki** kevés memóriájú gépen, például kis NAS-on vagy 1 GB-os virtuális gépen.
- Annak a résznek a blokkjai, amelyhez nem jön több adat, két perc után kiíródnak. Egy torrent leállítása, áthelyezése vagy átnevezése és a Rookparcel bezárása előbb mindent kiír.
- **Ha a Rookparcelt leállítják vagy összeomlik**, elvész, ami a gyorsítótárban volt (legfeljebb annak mérete). Semmi nem sérül: egy rész csak akkor számít letöltöttnek, ha ki van írva, az elveszett blokkok a következő indításkor nem mennek át az ellenőrzésen, és újra letöltődnek.

A **Lemezsor és fájlok** alatt:

| Beállítás | Jelentés | Alapérték |
|---|---|---|
| **Lemezírási sor (kB):** | Mennyi letöltött adat várakozhat a lemezre íráshoz; efölött a Rookparcel nem olvas a peerektől, amíg a lemez fel nem zárkózik. A 4 MB alatti értékek 4 MB-nak számítanak. | 1024 |
| **Megnyitott fájlok legnagyobb száma:** | Legfeljebb ennyi fájlt tart egyszerre nyitva; a többit bezárja, és szükség esetén újra megnyitja. Emelje meg, ha sok torrent vagy fájl dolgozik egyszerre. | 40 |
| **Lemez I/O szálak (a következő indítástól):** | A torrentadatokat író és olvasó szálak. | 10 |
| **Hash-szálak (nincs használatban):** | Kompatibilitás miatt marad meg; ez a verzió nem használja. Az ellenőrzések meghajtónként egyesével futnak, a Játék oldalon beállítva. | |

Ha a **Hely előzetes lefoglalása minden fájlnak** nincs bejelölve ([fent](#fájlok-előzetes-lefoglalása)), a fájl akkor jön létre, amikor az első adat megérkezik hozzá, Windowson pedig ritka (sparse) fájlként van megjelölve, így a vége közelébe írás nem készteti az NTFS-t arra, hogy az előtte lévő részt nullákkal töltse ki.

## A GTK ablakban és a webes felületen

- **GTK ablak** (Linux, BSD), **macOS** és a **webes felület**: a **.!ut hozzáfűzése a befejezetlen fájlokhoz** és a **Hely előzetes lefoglalása minden fájlnak** az Általános oldalon is megtalálható, a **Letöltéskor** alatt. A négyzet FreeBSD-n szürke, a webes felületen pedig akkor, ha a Rookparcel Windowson vagy FreeBSD-n fut.
- **macOS-alkalmazás**: ugyanazok az oldalak és beállítások; a Tulajdonságok azonnal érvénybe lépnek, **OK** nélkül ([A beállítások leírása](A-beállítások-leírása#különbségek-macos-en)).
- **GTK ablak** (Linux, BSD): ugyanaz a Mappák, Lemezgyorsítótár és Játék oldal. A meghajtótípusokat Linuxon, macOS-en és FreeBSD-n is felismeri, mindegyiken a rendszer saját módszereivel.
- **Webes felület**: ugyanezek az oldalak a **Tulajdonságok** alatt, a **Lemezgyorsítótár** a **Haladó** alatt, a lemezbeállítások a **Játék** alatt. Az ottani mappák a Rookparcelt futtató számítógép mappái, nem a böngészőé.
- **rookparcel-nox**: a `--save DIR` a letöltési mappát adja meg, a `--move-on-complete DIR` pedig áthelyezi a kész torrenteket; a többi beállítás a webes felület Tulajdonságok ablakában van.

## Kapcsolódó oldalak

- [Várólista és seedelés](Várólista-és-seedelés)
- [Hol tárolja a Rookparcel a fájljait](Hol-tárolja-a-Rookparcel-a-fájljait) (a beállítások és a torrentek állapota, nem a letöltések)
- [Torrentek kezelése](Torrentek-kezelése)
- [A beállítások leírása](A-beállítások-leírása)
