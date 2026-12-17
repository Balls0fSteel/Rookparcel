*Ez a [Transfer cap](Transfer-cap) oldal magyar fordítása. Eltérés esetén az angol oldal az irányadó.*

# Átviteli korlát

Ez az oldal a Rookparcel átviteli korlátját mutatja be: felső határ arra, hogy a Rookparcel egy időszakban mennyi adatot küldhet és fogadhat, és ha elérte, leállít minden átvitelt. Mobil adatcsomagokhoz és más, adatmennyiség szerint számlázott vagy lassított kapcsolatokhoz való. Úgy működik, mint a µTorrent 2.2.1 Transfer Cap funkciója.

*Új az 1.3.47-ben (az oldal és a korlát), az 1.3.48-ban (a mért kapcsolatok felismerése Windowson, GTK-n és a `rookparcel-nox`-ban) és az 1.3.49-ben (a Sebesség fül grafikonjai). Még nem szerepel kiadott verzióban.*

## Mit csinál

Ön megad egy mennyiséget, például 30 GB-ot, és egy időszakot: vagy az utolsó néhány napot, vagy minden hónapot egy Ön által választott naptól (a csomagja számlázási napjától). A Rookparcel megszámolja az időszak forgalmát. A korlát 90%-ánál figyelmeztethet. Ha eléri a korlátot, leállít minden átvitelt: a torrentek megállnak, a DHT leáll, és a bejövő kapcsolatokat elutasítja. Az átvitelek maguktól újraindulnak, ha az időszak a korlát alá kerül (például kiesik a legrégebbi nap, vagy új hónap kezdődik), ha megemeli a korlátot vagy kikapcsolja, illetve ha a **Folytatás mégis** gombot választja.

A korlát addig ki van kapcsolva, amíg be nem kapcsolja.

## Beállítás

1. Nyissa meg a **Beállítások > Tulajdonságok > Átviteli korlát** oldalt.
2. Jelölje be az **Átviteli korlát bekapcsolása** négyzetet.
3. A **Korlát típusa:** alatt válassza ki, melyik forgalom számít: **Feltöltések**, **Letöltések** vagy **Feltöltések + letöltések**.
4. Írja be a mennyiséget a **Sávszélesség-korlát:** mezőbe, mellette válassza a **MB** vagy a **GB** egységet. Az alapértelmezett mennyiség 30 GB.
5. Az **Időszak:** alatt válassza az **Az utolsó napok** (és állítsa be a **Napok:** értékét) vagy a **Minden hónap** (és állítsa be a **Kezdőnap:** értékét) lehetőséget.
6. A **Forgalom számítása:** alatt válassza ki, mikor számít a forgalom. Hagyja a **Mindig** lehetőséget, hacsak nem akarja a korlátot csak mért kapcsolaton ([lásd lent](#mért-kapcsolatokon)).
7. Hagyja bejelölve a **Figyelmeztessen a korlát 90%-ánál** négyzetet, ha értesítést szeretne a korlát elérése előtt.
8. Kattintson az **OK** gombra.

Ha a mennyiség nulla, az **OK** gombot elutasítja a „Az átviteli korlátnak nullánál nagyobbnak kell lennie." üzenettel. Ha a **Forgalom számítása:** alatt olyan adaptert választott, amely már nincs a listán, ezt kéri: „Válassza ki azt a hálózati adaptert, amelynek forgalma beleszámít a korlátba."

## A beállítások

| Beállítás | Mit csinál |
|---|---|
| **Átviteli korlát bekapcsolása** | Leállít minden átvitelt, amint az időszak forgalma eléri a korlátot, amíg az időszak a korlát alá nem kerül, a korlátot meg nem emelik, vagy a **Folytatás mégis** gombot nem választják. A DHT is leáll. |
| **Korlát típusa:** | Melyik forgalom számít bele a korlátba: **Feltöltések** (amit a Rookparcel küld), **Letöltések** (amit fogad) vagy **Feltöltések + letöltések**. |
| **Sávszélesség-korlát:** | A korlát, mellette **MB** vagy **GB**. Ezek bináris egységek, mint a Rookparcelben mindenhol: 1 GB 1024 MB. |
| **Időszak:** | **Az utolsó napok**: a mai nap és az előtte lévők, így minden nap kiesik a legrégebbi. **Minden hónap**: az alatta megadott nap éjfelétől, mint egy mobilcsomag számlája. |
| **Napok:** | Az **Az utolsó napok** esetén: hány napot, a mait is beleértve, fed le a korlát (1-től 31-ig). |
| **Kezdőnap:** | A **Minden hónap** esetén: a hónap azon napja, amelyen az időszak helyi éjfélkor újra kezdődik (1-től 31-ig). A 29., 30. vagy 31. nap egy rövidebb hónap utolsó napját jelenti. |
| **Forgalom számítása:** | Mikor számít a forgalom: **Mindig**, **Mért kapcsolatokon** vagy **Amíg a(z) *adapter* csatlakozik**, minden hálózati adapterhez egy-egy sorral. A nem számító forgalom így is szerepel az előzményekben. |
| **Figyelmeztessen a korlát 90%-ánál** | Értesítést mutat, amint az időszak eléri a korlát 90%-át; újra csak akkor, ha közben 80% alá esett. |
| **Használati előzmények a kiválasztott időszakra** | Az aktuális időszakban számolt forgalom és egy grafikon ([lásd lent](#a-használati-előzmények)), az **Előzmények törlése** és a **Folytatás mégis** gombbal. |

Az oldal dátumai a számítógép napjait és időzónáját követik.

## Mi számít bele

A Rookparcel a hálózaton a teljes forgalmát számolja, a fejlécekkel együtt: a partnerekkel, a DHT-val, a trackerekkel és a webes seedekkel folytatott adatforgalmat. A szolgáltatója mérője így is kissé eltérhet. Az RSS-csatornák, a keresések és a frissítésellenőrzések nem számítanak bele.

## A figyelmeztetés és a leállás

- **90%-nál**, ha a **Figyelmeztessen a korlát 90%-ánál** be van kapcsolva, értesítést kap: „Átviteli korlát: 90.2 % felhasználva (…)." a saját számaival. Újra csak azután jön, hogy a használat 80% alá esett.
- **A korlátnál** ezt kapja: „Az átviteli korlát elérve (…): minden átvitel leállt.", és az állapotsor a **Az átviteli korlát leállította** szöveget mutatja. Kattintson rá az Átviteli korlát oldal megnyitásához (a szövegbuborék szerint „Kattintson az átviteli korlát beállításainak megnyitásához").
- **Amikor az átvitelek újra futnak**, a Napló ezt írja: „Átviteli korlát: az átvitelek újra futnak."

Az értesítések a rendszer értesítéseként jelennek meg (Windowson tálcabuborékként, lásd [Tálca, értesítések és indítás](Tálca-értesítések-és-indítás)), ha a **Buborékértesítések a tálcán** be van kapcsolva, és mindegyik a Naplóba is bekerül.

A **Folytatás mégis** (az Átviteli korlát oldal egyik gombja) hagyja, hogy az átvitelek a korláton túl is fussanak, amíg az időszak a korlát alá nem kerül, vagy a korlát beállításai meg nem változnak. Újraindítás után is megmarad. Amíg érvényben van, az állapotsor az **Átviteli korlát túllépve** szöveget mutatja.

Az **Előzmények törlése** elfelejti minden nap forgalmát, így az időszak nulláról indul újra. Ezt kérdezi: „Törli az átviteli korlát használati előzményeit? Ez nem vonható vissza.", és valóban nem vonható vissza.

## Mért kapcsolatokon

Mért kapcsolat az, amelyen adatmennyiség szerint fizet, vagy korlátozott a keret, például egy mobilcsomag vagy egy telefon hotspotja. Ha a **Forgalom számítása:** értéke **Mért kapcsolatokon**, csak az a forgalom számít bele, amelyet akkor küldtek, amikor a rendszer szerint a kapcsolat mért, vagy ezt nem tudja megállapítani, és a korlát is csak ilyenkor állítja le az átviteleket.

Hogyan tudja a rendszer:

| Rendszer | Mértnek számít |
|---|---|
| Windows | A hálózat költsége rögzített vagy változó: a Windows hálózati beállításaiban a **Mért kapcsolat**, vagy egy mobilhálózati kapcsolat. A Rookparcel nagyjából percenként rákérdez. |
| macOS | A kapcsolat *drága* (mobilhálózati kapcsolat vagy egy telefon hotspotja) vagy *korlátozott* (az adatforgalom-takarékos mód az interfészen). |
| Linux | A GTK-s ablakkal: a NetworkManager mért kapcsolat beállítása, a GIO-n keresztül. A `rookparcel-nox`-szal: a NetworkManager mért kapcsolat beállítása, nagyjából percenként a `busctl`-lel kiolvasva, ha a `busctl` és a NetworkManager megvan. |
| FreeBSD, tárolók, bármi más | Ismeretlen. |

Ha a rendszer nem tudja megmondani, az oldal ezt írja: „A rendszer nem tudja megmondani, hogy a kapcsolat mért-e, ezért minden forgalom számít.", és a korlát érvényes. Ha a kapcsolat nem mért, ezt írja: „A korlát most nem érvényes: a forgalom nem számít bele."

### Adapter választása helyette

Az **Amíg a(z) *adapter* csatlakozik** csak addig számolja a forgalmat, amíg az a hálózati adapter csatlakozik, például a telefon megosztott kapcsolata. Minden rendszeren működik.

## A használati előzmények

A **Használati előzmények a kiválasztott időszakra** alatt az oldal megmutatja:

- mennyi van felhasználva, például „1.2 GB / 30.0 GB felhasználva (4.0 %)", vagy „Az átviteli korlát ki van kapcsolva.";
- az időszak **Feltöltve:** és **Letöltve:** értékét, a „*dátum* óta" sort, a **Minden hónap** esetén pedig az „Újra kezdődik: *dátum*" sort;
- egy grafikont, naponta egy oszloppal. A letöltések a feltöltések alatt, a sebességgrafikon színeivel vannak rajzolva, az aktuális időszak napjai árnyékoltak, a folyamatos összeg a kiemelőszínű vonal, a korlát pedig a szövegszínű vonal.

Ha az előzményfájl nem olvasható, az oldal ezt írja: „A használati előzményeket nem sikerült beolvasni, ezért újrakezdődtek."; ha nem írható, ezt: „A használati előzmények nem menthetők."

## Statisztika és a Sebesség fül

A **Súgó > Statisztika** két csoportot tartalmaz a korláthoz:

- **Ma**: **Feltöltve:** és **Letöltve:** a helyi éjfél óta.
- **Átviteli korlát**: **Felhasználva:** (ugyanaz a sor, mint fent, vagy „Az átviteli korlát ki van kapcsolva.") és **Időszak kezdete:**.

A részletek panel **Sebesség** füle grafikonválasztó listát tartalmaz (mint a µTorrent 2.2.1-ben):

- **Feltöltések + letöltések**: az utolsó tíz perc sebességei, mint eddig.
- **Átviteli korlát**: az időszak eddig a korláthoz képest. Kikapcsolt korlát esetén a fül ezt közli.
- **Átviteli előzmények**: minden megszámolt bájt, naponta egy oszlop 60 napon át, korlátvonal nélkül, akár számított bele a forgalom a korlátba, akár nem.

A választás addig él, amíg be nem zárja a Rookparcelt. Lásd: [Torrent-részletek és fájlok](Torrent-részletek-és-fájlok#sebesség).

## Hol vannak az előzmények

Az előzmények a `usage.dat` fájlban vannak, ugyanabban a mappában, mint a torrentlista (Windowson és macOS-en a `state` mappa). Az elmúlt 400 nap minden napjának forgalmát tartalmazza. Lásd: [Hol tárolja a Rookparcel a fájljait](Hol-tárolja-a-Rookparcel-a-fájljait).

Az újrakezdéshez használja az **Előzmények törlése** gombot. Ha áthelyezi a mappát, az előzmények vele mennek.

## Eltérések platformonként

- **Windows:** az oldal, az állapotsor kattintása és a tálcabuborékok a fent leírtak szerint működnek.
- **GTK (Linux, BSD):** ugyanaz az oldal és állapotsor; az értesítések asztali értesítések.
- **macOS:** ugyanaz az oldal és állapotsor; az értesítések felhasználói értesítések. A mért kapcsolat ellenőrzése a rendszer *drága* és *korlátozott* jelzését használja.
- **Webes felület:** a webes felület Tulajdonságai között is megvan az Átviteli korlát oldal, a grafikonnal és a gombokkal. Az értesítés zárható szalagként jelenik meg, az állapotsor **Az átviteli korlát leállította** szövege pedig megnyitja az oldalt. Egy asztali ablak vagy a `rookparcel-nox` webes felülete annak a programnak a korlátját mutatja, amelyben fut.
- **Távoli ablakok:** egy másik Rookparcelhez csatlakozó ablak ([Távvezérlés](Távvezérlés)) a szervere korlátját és előzményeit követi, nem a saját számítógépéét.
- **`rookparcel-nox`:** ablak nélkül a konzolján kiírja a figyelmeztetést és a leállást. A korlátot a webes felület Tulajdonságai között állítsa be; lásd: [A rookparcel-nox futtatása](A-rookparcel-nox-futtatása).

## Kapcsolódó oldalak

- [Sebességkorlátok és ütemező](Sebességkorlátok-és-ütemező)
- [Várólista és seedelés](Várólista-és-seedelés)
- [A beállítások leírása](A-beállítások-leírása#átviteli-korlát)
- [Webes felület](Webes-felület)
