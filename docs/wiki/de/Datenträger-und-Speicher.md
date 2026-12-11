*Dies ist eine Übersetzung der englischen Seite [Disk and storage](Disk-and-storage). Maßgeblich ist die englische Seite.*

# Datenträger und Speicher

Diese Seite beschreibt, wohin Rookparcel Downloads legt und wie es sie verschiebt, und wie es mit Ihren Festplatten umgeht: intelligente Festplatten-E/A (schonende Prüfungen, Abstimmung je Laufwerkstyp, Abbremsen, solange eine Festplatte ausgelastet ist) und der Lesecache der Festplatte.

## Wohin Downloads gehen

Unter **Optionen > Einstellungen > Ordner**, unter **Ort der heruntergeladenen Dateien**:

| Einstellung | Bedeutung |
|---|---|
| **Neue Downloads speichern in** | Der Ordner, in dem neue Torrents gespeichert werden, sofern Sie im Fenster „Neuen Torrent hinzufügen“ keinen anderen wählen. |
| **Abgeschlossene Downloads verschieben nach** | Wenn ein Torrent fertig heruntergeladen ist, werden seine Dateien in den darunter stehenden Ordner verschoben, und er seedet von dort weiter. |
| **Label des Torrents anhängen** | Neben dem Kästchen darüber: Ein fertiger Torrent mit einem Label wird in einen nach dem Label benannten Ordner verschoben, innerhalb des Ordners für abgeschlossene Downloads. |
| **Nur aus dem Standard-Downloadordner verschieben** | Verschiebt nur Torrents, die im Ordner für neue Downloads gespeichert sind; Torrents, die Sie anderswo gespeichert haben, bleiben, wo sie sind. Standardmäßig an. |

Der Einrichtungsassistent fragt beim ersten Start nach dem Download-Ordner: siehe [Erster Start](Erster-Start).

Dieselbe Seite verwaltet auch Kopien von .torrent-Dateien und lädt sie aus einem überwachten Ordner (**Ort der .torrent-Dateien**): siehe [Torrents hinzufügen](Torrents-hinzufügen).

### Abgeschlossene Downloads verschieben

1. Haken Sie **Abgeschlossene Downloads verschieben nach** an und wählen Sie den Ordner.
2. Haken Sie **Label des Torrents anhängen** an, wenn Sie nach Labels sortieren, zum Beispiel `D:\Done\Movies` für Torrents mit dem Label „Movies“. Ein Torrent ohne Label kommt direkt in den Ordner.
3. Entscheiden Sie über **Nur aus dem Standard-Downloadordner verschieben** (oben).
4. Klicken Sie auf **OK**.

Es gilt für Torrents, die ab jetzt fertig werden; früher fertig gewordene Torrents bleiben, wo sie sind. Solange die Dateien eines Torrents verschoben werden, zeigt sein Status **Wird verschoben**, und das **Protokoll** meldet „moving the completed download to ...“. Es zählt das Label, das ein Torrent beim Fertigwerden hat, also legen Sie Labels fest, bevor der Download abgeschlossen ist.

### Einen Torrent selbst verschieben

Klicken Sie mit der rechten Maustaste auf Torrents und wählen Sie **Erweitert > Speicherort festlegen...**, um einen Ordner zu wählen und ihre Dateien dorthin zu verschieben. Gleichnamige Dateien, die schon in diesem Ordner liegen, werden ersetzt. Der Eintrag ist grau, solange der Torrent bereits verschoben wird. Eine einzelne Datei eines Torrents lässt sich mit **Verschieben...** im Reiter „Dateien“ verschieben: siehe [Torrent-Details und Dateien](Torrent-Details-und-Dateien).

### Schließen, während Dateien verschoben werden

Wenn Sie beenden, während Dateien verschoben werden, wartet das Schließen-Fenster mit Fortschrittsanzeige auf die Verschiebungen, denn ein Abbruch mittendrin könnte einen Torrent halb in dem einen und halb in dem anderen Ordner zurücklassen. **Jetzt beenden** fragt zuerst nach und sagt, was es rückgängig machen würde: Die Dateien des Torrents bleiben im alten Ordner, was in den neuen kopiert wurde, wird gelöscht, und Sie können ihn später erneut verschieben.

### Unvollständige Dateien und .!ut

*Neu in 1.2.63.* Ist **Optionen > Einstellungen > Allgemein > An unvollständige Dateien .!ut anhängen** angehakt (unter **Beim Herunterladen**, standardmäßig aus), wird eine Datei, die noch heruntergeladen wird, mit `.!ut` nach ihrem Namen gespeichert, zum Beispiel `film.mkv.!ut`. Sobald die ganze Datei heruntergeladen ist und ihre Prüfung bestanden hat, erhält sie ihren normalen Namen, während der Rest des Torrents weiterläuft.

- **Warum:** Mediaplayer, Dateiüberwachungen und [Sonarr und Radarr](Sonarr-Radarr-und-Prowlarr) sehen eine Datei erst unter ihrem richtigen Namen, wenn sie vollständig ist, sodass nichts eine halbe Datei öffnet oder importiert. So benennt µTorrent unfertige Dateien.
- **Ein- oder Ausschalten** benennt die Dateien laufender Torrents sofort um und die gestoppter Torrents, wenn sie das nächste Mal starten.
- **Was es nie bekommt:** leere Dateien, die Füll-Dateien (Padding), die manche Torrents enthalten, eine Datei, deren Name mit dem Suffix zu lang würde, und eine Datei, deren Name mit dem Suffix eine andere Datei oder ein anderer Ordner desselben Torrents ist (ein Torrent, der sowohl `x` als auch `x.!ut` enthält): Sie behält ihren einfachen Namen. Eine Datei, die Sie im Reiter „Dateien“ umbenannt haben, erhält `.!ut` nach ihrem neuen Namen.
- **Reiter „Dateien“:** **Öffnen** und **Ordner öffnen** finden die Datei unter ihrem `.!ut`-Namen. Die Web-UI und ihre API zeigen die einfachen Namen.
- **Eine Datei, die ein anderes Programm geöffnet hat** (unter Windows zum Beispiel ein Player, der sie nicht freigibt), behält ihren jetzigen Namen, bis sie umbenannt werden kann. Das Protokoll sagt das einmal, und Rookparcel versucht es etwa alle 30 Sekunden erneut sowie beim nächsten Start. Der Torrent arbeitet währenddessen weiter.
- **Eine vorhandene Datei wird nie überschrieben.** Liegen sowohl `film.mkv` als auch `film.mkv.!ut` im Ordner, bleibt die fertige Datei als `film.mkv.!ut`. Das Protokoll sagt das einmal. Entfernen Sie die andere Datei, halten Sie den Torrent dann an und setzen Sie ihn fort, damit sie umbenannt wird.
- **Verschieben...** im Reiter „Dateien“ übernimmt für eine noch nicht heruntergeladene Datei die Datei, auf die gezeigt wird, unter dem Namen, den sie dort hat: `film.mkv`, `film.mkv.!ut` oder `film.mkv.!qB`. Führen Sie **Erneut prüfen** aus, damit ihre Teile gezählt werden.
- **Speicherort festlegen** ersetzt eine gleichnamige Datei im neuen Ordner, auch eine dortige `film.mkv`, während die verschobene Datei noch `film.mkv.!ut` heißt. Eine noch nicht heruntergeladene Datei wird aus dem neuen Ordner unter demjenigen dieser Namen übernommen, den sie dort hat.

**Wenn Sie von µTorrent oder qBittorrent kommen.** Ob das Kästchen angehakt ist oder nicht: Eine Datei, die unter dem erwarteten Namen fehlt, wird mit `.!ut` (dem Suffix von µTorrent) und mit `.!qB` (qBittorrents „Append .!qB extension to incomplete files“) gesucht. Ein [importierter](Import-aus-uTorrent-und-qBittorrent) oder erneut hinzugefügter Torrent, bei dem **Speichern in** auf seinen alten Ordner gesetzt ist, macht deshalb mit seinen Teildateien weiter, statt von vorn anzufangen. Sie werden dann in den Namen umbenannt, den Rookparcel ihnen gibt: `.!ut`, solange sie unfertig sind und das Kästchen angehakt ist, sonst der einfache Name. qBittorrents separater Ordner für unvollständige Dateien und seine `.unwanted`-Ordner werden nicht durchsucht.

**Entfernen und > Daten löschen** löscht eine `.!ut`- oder `.!qB`-Datei nur, wenn sie Daten dieses Torrents enthält: Rookparcel hat in sie geschrieben, oder Teile darin haben ihre Prüfung bestanden (oder Rookparcel hat sie mit [Speicherplatz für alle Dateien vorab belegen](#dateien-vorab-belegen) angelegt). Eine Teildatei dieses Namens, die der Torrent nie berührt hat (die eines anderen Programms oder eine aufgenommene, aber noch nicht geprüfte), bleibt erhalten, und das Protokoll nennt sie.

### Dateien vorab belegen

*Neu in 1.2.141.* Ist **Optionen > Einstellungen > Allgemein > Speicherplatz für alle Dateien vorab belegen** angehakt (unter **Beim Herunterladen**, standardmäßig aus), legt Rookparcel jede Datei in ihrer vollen Größe und mit reserviertem Speicherplatz an, bevor etwas davon heruntergeladen wird: die gewünschten Dateien eines Torrents beim Start und eine Datei, die Sie von **Nicht herunterladen** auf eine andere Priorität stellen, sofort.

- **Was es bringt:** Ein Download, der nicht passt, stoppt gleich beim Start mit einem Fehler, der die Datei und „No space left on device“ nennt, statt kurz vor dem Ende, und das Dateisystem kann jede Datei in wenigen Fragmenten halten. Eine Festplatte liest eine solche Datei schneller zurück; eine SSD gewinnt dadurch nichts. Auf einer Testplatte lag eine 4-GB-Datei, die Stück für Stück in zufälliger Reihenfolge heruntergeladen wurde, ohne das Kästchen in 56 bis 123 Fragmenten und mit ihm in 3. Von einer USB-Festplatte zurückgelesen, brauchten so geschriebene 2-GB-Dateien unter XFS in rund 2000 Fragmenten 26 s, mit dem Kästchen 13 s, unter ext4 14,7 s gegen 13,5 s; ext4 hält sie von sich aus in weniger Fragmenten.
- **Was es kostet:** Zum Reservieren des Platzes wird nichts geschrieben, der Start eines Torrents dauert also nicht länger. Der vom System angezeigte freie Speicher sinkt sofort um die volle Größe des Torrents.
- **Unverändert gelassen:** Dateien, die schon auf der Platte liegen (teilweise heruntergeladen oder von einem anderen Programm übernommen), und Dateien, die auf **Nicht herunterladen** stehen. Leere Dateien und Füll-Dateien (Padding) brauchen keinen Platz. Eine Datei, die Sie nach dem Anlegen auf **Nicht herunterladen** stellen, behält ihre volle Größe.
- **Bei angehaktem An unvollständige Dateien .!ut anhängen** werden die Dateien unter ihren `.!ut`-Namen angelegt. Eine Datei, die komplett war und nun fehlt (etwa von Sonarr verschoben), wird stattdessen beim Herunterladen angelegt, damit keine leere Datei in voller Größe unter ihrem echten Namen erscheint.
- **Ein Magnet-Link, der auf sein Fenster Torrent hinzufügen wartet** (es erscheint, sobald seine Metadaten da sind), belegt nichts, bis das Fenster beantwortet ist, denn es kann den Ordner ändern; seine Dateien werden belegt, wenn ihre ersten Daten ankommen.
- **Linux und macOS:** Der eigene Aufruf des Dateisystems reserviert den Platz (`fallocate` unter Linux, `F_PREALLOCATE` unter macOS). Manche Dateisysteme haben keinen solchen Aufruf, und manche nehmen ihn an, füllen die Dateien aber trotzdem mit Nullen: NTFS-, FAT- und exFAT-Laufwerke (ein USB-Stick, eine mit Windows geteilte Platte) und SMB-Freigaben, unter macOS alles außer APFS und Mac OS Extended (unter Linux gemessen: Ein Schreibvorgang nahe dem Ende einer reservierten 3-GB-Datei auf einem NTFS-Laufwerk dauerte 8,6 s, während NTFS den Teil davor füllte). Dort reserviert Rookparcel nichts: Das **Protokoll** sagt einmal pro Prüfung, dass das Dateisystem des Speicherordners keinen Platz reservieren kann, ohne in die Dateien zu schreiben, und die Dateien werden beim Herunterladen angelegt, wie bei ausgeschaltetem Kästchen. Auf Copy-on-Write-Dateisystemen (Btrfs, ZFS, APFS) hängt es vom Dateisystem ab, wie weit die Reservierung eine Datei in wenigen Fragmenten hält.
- **Windows: nicht verfügbar**, und das Kästchen ist grau. Windows gibt einem normalen Programm keinen Aufruf, der Platz reserviert, ohne ihn zu beschreiben: Rookparcel könnte nur zuerst jede Datei voller Nullen schreiben, was alles doppelt schreibt und jeden Torrent vor dem Download warten lässt (gemessen: etwa eine halbe Minute pro 4 GB auf einer USB-Festplatte). Stattdessen markiert Rookparcel seine Dateien als Sparse-Dateien (dünn besetzt), sodass ein Schreiben nahe dem Ende einer Datei NTFS nie dazu bringt, den Teil davor mit Nullen zu füllen.
- **FreeBSD: ebenfalls nicht verfügbar**, und das Kästchen ist grau: Sein Aufruf füllt die Datei auf UFS-Laufwerken mit Nullen, zum selben Preis wie unter Windows, und ZFS hat keinen.
- **Ein Fenster auf Rookparcel auf einem anderen Computer** (siehe [Fernsteuerung](Fernsteuerung)) zeigt das Kästchen angehakt oder nicht, wie es dort eingestellt ist, und kann es unter Windows für einen Linux- oder macOS-Host einschalten.
- **Erneut prüfen** bei einem Torrent mit vorab belegten Dateien liest jede Datei vollständig, da alle Dateien in voller Größe da sind; es dauert also so lange wie das Prüfen eines fertigen Downloads. Auch das Verschieben eines solchen Torrents auf ein anderes Laufwerk kopiert jede Datei vollständig.

## Wenn ein Laufwerk oder eine Freigabe fehlt

*Neu in 1.2.76.* Findet ein Torrent, der bereits heruntergeladene Daten hatte, beim Start keine seiner Dateien, oder ist sein Speicherordner weg (ein USB-Laufwerk abgezogen, eine Netzwerkfreigabe oder ein Mount nicht da, ein Laufwerksbuchstabe noch nicht bereit), lädt Rookparcel die Daten nicht erneut herunter. Der Torrent stoppt mit einem Fehler, der mit dem fehlenden Pfad beginnt und **files missing (the drive, share or folder is not available)** sagt, und behält die Teile, die er hatte. Alle 30 Sekunden schaut Rookparcel erneut nach, und sobald der Ordner wieder da ist, startet der Torrent von selbst und macht weiter, ohne die Dateien erneut zu prüfen. Dasselbe geschieht, wenn das Laufwerk verschwindet, während ein Torrent herunterlädt. Rookparcel in der Zwischenzeit zu schließen ändert nichts: Der nächste Start findet den Torrent wieder fehlend oder wieder da. **Starten** bei einem angehaltenen Torrent versucht es sofort, und er wird wieder gehalten, wenn die Dateien noch fehlen. Ein gehaltener Torrent hat einen Fehler, sodass [Automatisches Herunterfahren](Automatisches-Herunterfahren) nicht auf ihn wartet.

Fehlen nur einige Dateien eines Torrents (von Hand oder von einem Virenscanner gelöscht), werden nur deren Teile erneut heruntergeladen. Löschen Sie den ganzen Ordner eines Torrents von Hand, wird der Torrent ebenfalls gehalten. Um die alten Daten eines gehaltenen Torrents aufzugeben und sie neu herunterzuladen oder um zu übernehmen, was jetzt auf der Festplatte liegt, verwenden Sie **Erneut prüfen**: Es prüft die vorhandenen Dateien und lädt den Rest herunter.

## Dateien über 4 GB auf FAT32-Laufwerken

*Neu in 1.3.14.* Speicherkarten und USB-Sticks sind oft mit FAT32 formatiert, das keine Datei von 4 GB oder mehr aufnehmen kann. Rookparcel prüft das jetzt vor dem Herunterladen: Ein Torrent mit einer solchen Datei, der auf einem FAT32-Laufwerk gespeichert wird, hält mit einem Fehler an, der die Datei nennt und sagt, dass sie **zu groß für dieses Laufwerk** ist (*too large for this drive*). Auf dem Laufwerk wird nichts angelegt. Dasselbe gilt, wenn Sie eine solche Datei von **Nicht herunterladen** auf Herunterladen stellen, und ein Verschieben auf ein FAT32-Laufwerk (von Hand oder über **Abgeschlossene Downloads verschieben nach:**) verschiebt nichts.

Um sie herunterzuladen, wählen Sie einen Ordner auf einem anderen Laufwerk, stellen die große Datei auf **Nicht herunterladen** oder formatieren das Laufwerk mit exFAT (das Formatieren löscht es) und klicken dann auf **Starten**. exFAT und die anderen üblichen Dateisysteme haben diese Grenze nicht.

## Intelligente Festplatten-E/A

Die intelligente Festplatten-E/A hält den Computer reaktionsschnell, während Rookparcel liest und schreibt. Ihre Einstellungen finden Sie unter **Optionen > Einstellungen > Gaming** (eine Seite direkt über „Erweitert“ in der Seitenliste).

Das Kästchen **Intelligente Festplatten-E/A verwenden** im Einrichtungsassistenten schaltet alle vier Teile gemeinsam ein oder aus. Die Abstimmung je Laufwerk und seit 1.3.15 Downloads im Tempo des Laufwerks sind von Anfang an an; das Kästchen fügt schonende Prüfungen und das Abbremsen der Uploads hinzu, solange eine Festplatte ausgelastet ist. *Der Einrichtungsassistent ist neu in 1.1.62. Die Einstellungen gibt es seit 1.1.40; seit 1.2.79 stehen sie auf der Seite „Gaming“, und schonende Prüfungen sind zunächst aus.*

### Prüfung

Eine Prüfung (zum Beispiel nach **Erneut prüfen**) liest jedes Teil von der Festplatte und vergleicht es mit dem Torrent. Unter **Prüfung**:

| Einstellung | Bedeutung | Standard |
|---|---|---|
| **Torrents schonend prüfen (niedrige Priorität, anderen Programmen den Vortritt lassen)** | Prüft mit der Hintergrund-Festplattenpriorität des Systems, lässt die zwischengespeicherten Dateien anderer Programme in Ruhe und pausiert, solange Lesezugriffe langsamer als gewöhnlich sind, damit der Computer reaktionsschnell bleibt. Prüfungen dauern länger, solange die Festplatte ausgelastet ist. | Aus |
| **Prüfung begrenzen auf (MB/s):** | Begrenzt die Lesegeschwindigkeit jeder Prüfung, für eine Festplatte, die selbst bei schonenden Prüfungen noch hinterherhinkt. Hier sind 1 MB 1.000.000 Bytes. | Aus, 100 |
| **Gleichzeitig geprüfte Laufwerke (ein Torrent je Laufwerk):** | Wie viele Laufwerke gleichzeitig geprüft werden, ein Torrent je Laufwerk; Torrents auf demselben Laufwerk warten, bis sie an der Reihe sind. Von 1 bis 8. | 4 |

Prüfungen von Torrents auf verschiedenen Laufwerken laufen nebeneinander; zwei Torrents auf einem Laufwerk werden nacheinander geprüft, damit das Laufwerk nicht zwischen ihnen hin- und herspringt. Der Status zeigt **Zur Prüfung eingereiht** für einen Torrent, der wartet, und dann **Prüfe** mit dem Prozentwert. *Der Status „eingereiht“ ist neu in 1.2.76; zuvor zeigte eine wartende Prüfung „Checking 0.0 %“.* Eine Prüfung, die Sie mit **Erneut prüfen** anfordern, wartet nicht auf einen freien Platz in der Torrent-Warteschlange ([Warteschlange und Seeding](Warteschlange-und-Seeding)).

*Neu in 1.2.76.* Eine Datei, die existiert, aber nicht gelesen werden kann (ein anderes Programm hält sie, oder Sie haben keine Berechtigung), stoppt die Prüfung mit einem Dateifehler, statt ihre Teile als fehlend zu zählen und erneut herunterzuladen. Eine Datei, die gar nicht da ist, verliert weiterhin nur ihre eigenen Teile.

### Laufwerke

| Einstellung | Bedeutung | Standard |
|---|---|---|
| **An den Laufwerkstyp anpassen (SSD, Festplatte, Netzwerk)** | Erkennt, ob sich jeder Speicherordner auf einer SSD, einer Festplatte, einem Wechsellaufwerk oder einer Netzwerkfreigabe befindet. Eine Festplatte oder ein Wechsellaufwerk bekommt dann höchstens zwei Festplattenaufträge gleichzeitig, ein Netzwerkserver vier, damit sie nicht überlastet werden. | An |

Das Protokoll listet die beim Start gefundenen Laufwerke auf, etwa „Disk I/O: drive D: (HDD, SATA)“. USB-Adapter, RAID-Controller und virtuelle Maschinen melden oft den falschen Typ.

**Eine falsche Vermutung korrigieren.** Verwenden Sie `drive_overrides` unter **Optionen > Einstellungen > Erweitert**: durch Kommas getrennte `Pfad=Typ`-Paare, wobei der Typ einer von `ssd`, `hdd`, `network` oder `removable` ist, zum Beispiel `D:/=hdd, E:/=removable`. Der am längsten passende Pfad gewinnt.

1. Öffnen Sie **Erweitert** und geben Sie `drive_overrides` bei **Filter** ein.
2. Wählen Sie die Zeile aus, geben Sie die Paare bei **Wert** ein und klicken Sie auf **Setzen**.
3. Klicken Sie auf **OK** oder **Übernehmen**.

![Einstellungen, Seite „Erweitert“](images/prefs-advanced.png)

### Wenn die Festplatte ausgelastet ist

Unter **Wenn die Festplatte ausgelastet ist**:

| Einstellung | Bedeutung |
|---|---|
| **Downloads verlangsamen (Schreibzugriffe)** | *Seit 1.3.15 standardmäßig an, und es arbeitet anders.* Downloads richten sich danach, was jedes Laufwerk wirklich schreibt. Rookparcel übergibt dem Laufwerk seine Daten in Paketen von etwa einer Sekunde Schreibarbeit und wartet jedes ab, statt Gigabytes im Speicher anzuhäufen. Solange ein Laufwerk zurückfällt (eine Speicherkarte, ein USB-Stick, eine ausgelastete Festplatte), wird der Download etwas unter der Rate begrenzt, die das Laufwerk schafft. Ein Laufwerk, das mithält, wird nie begrenzt. Vor 1.3.15 (standardmäßig aus) richtete es sich nach der Dauer einzelner Schreibzugriffe, was eine Speicherkarte erst zeigt, wenn sie minutenlang stehen bleibt. |
| **Der Reihe nach herunterladen, solange die Festplatte zu langsam ist** | *Neu in 1.3.16*, standardmäßig aus, unter dem Kästchen darüber. Solange ein Laufwerk nicht mithält und Downloads seinetwegen abgebremst werden, laden die dort gespeicherten Torrents ihre Teile weitgehend der Reihe nach: zuerst die nächsten 128 MB jedes Torrents, die seltensten davon zuerst, dann den Rest der Reihe nach. Eine Speicherkarte oder ein USB-Stick schreibt dann viel schneller (gemessen auf einer SD-Karte: 1 GB in 52–59 s an einer 40-MB/s-Leitung, gegen 70 s mit dem Abbremsen allein und 96 s vor 1.3.15), und eine Festplatte muss weniger suchen. Der Schwarm bekommt seltene Teile etwas später von Ihnen, nur solange das Laufwerk die Grenze ist. Ein Torrent mit **Sequenziell herunterladen** behält diese Reihenfolge. |
| **Uploads verlangsamen (Lesezugriffe)** | Standardmäßig aus. Solange ein Laufwerk Lesezugriffe deutlich langsamer als gewöhnlich beantwortet, wird die Upload-Rate schrittweise halbiert, nie unter 50 kB/s, und darf wieder wachsen, sobald die Festplatte ruhig ist. Das Seeding lädt dann weniger hoch, was bei Trackern wichtig ist, die Ihr Verhältnis zählen. |

Sie heben Ihre eigenen Limits nie an. Das Abbremsen ist eine Obergrenze je Richtung, die mit [Niedrigen Ping halten](Niedrigen-Ping-halten) geteilt wird: Die niedrigere Obergrenze gilt. Solange sie eine Richtung zurückhält, zeigt die Statusleiste sie als „(auto ...)“ an, und das Protokoll hat eine Zeile dazu.

## Festplatten-Cache und Dateien

Unter **Optionen > Einstellungen > Erweitert > Festplatten-Cache** finden Sie den Lesecache und die Festplatten-Warteschlange. Die meisten brauchen sie nie zu ändern.

Unter **Lesecache**:

| Einstellung | Bedeutung | Standard |
|---|---|---|
| **Lesezugriffe auf die Festplatte zwischenspeichern** | Hält zuletzt gelesene Teile im Speicher und liest einen Block, den Peers anfordern, zusammen mit seinen Nachbarn, was beim Seeding Festplattenzugriffe spart. | An |
| **Automatische Cachegröße überschreiben (MB):** | Verwendet die daneben stehende Größe statt der automatischen 32 MB. Ein größerer Cache kann bei viel Seeding helfen, auf Kosten von Speicher. | Aus |
| **Blöcke entfernen, die länger ungenutzt sind als (Sekunden):** | Verwirft zwischengespeicherte Blöcke, die in dieser Zeit kein Peer angefordert hat. Aus bleiben sie, bis neuere Blöcke sie verdrängen. | An, 300 |

**Schreibcache** (ab 1.2.131). Downloads haben einen eigenen Schreibcache: Die Blöcke eines Teils bleiben im Speicher, bis der Teil vollständig ist, und werden dann zusammen geschrieben. So wird eine langsam geladene Datei nicht über die Festplatte verstreut und lässt sich später schneller lesen: Auf einer USB-Festplatte bei 5 MB/s hatte die Datei etwa ein Drittel weniger Fragmente und wurde etwa 10 % schneller gelesen. Bei voller Geschwindigkeit macht er keinen messbaren Unterschied, und auf einer SSD bringt er nichts, kostet aber nur den Speicher. Geschrieben wird in jedem Fall über den Cache des Systems.

Ab 1.2.137 hat die Seite Festplatten-Cache ein Kästchen dafür, **Schreibzugriffe auf die Festplatte zwischenspeichern** (dasselbe wie `use_write_cache` unten). Seine Größe wird nur in der Tabelle unter **Erweitert** eingestellt (geben Sie `write_cache` bei **Filter** ein):

| Einstellung | Bedeutung | Standard |
|---|---|---|
| `use_write_cache` | Schaltet den Schreibcache ein oder aus. | true |
| `write_cache_size` | Seine Größe in Blöcken zu 16 KiB, geteilt von allen Festplatten-Threads. -1 ist automatisch, 4096 Blöcke (64 MB); 0 schaltet ihn aus; 16384 sind 256 MB; höchstens 262144 (4 GB). | -1 |

- **Wenn er voll ist**, werden die Teile mit den meisten Blöcken zuerst geschrieben, auch unfertige: Diese Teile werden dann geschrieben wie ohne Cache. Ein für einen Download zu kleiner Cache kostet also nichts, er hilft nur weniger.
- **Erhöhen** Sie ihn, wenn Sie auf eine Festplatte laden, oft Torrents mit großen Teilen (8 oder 16 MB) und vielen Peers haben und Speicher übrig ist: 30 Peers, die jeder einen anderen Teil von 16 MB füllen, brauchen etwa 480 MB, damit jeder Teil ganz bleibt. Wie viel das bringt, hat noch niemand gemessen.
- **Verkleinern oder ausschalten** Sie ihn auf einem Computer mit wenig Speicher, etwa einem kleinen NAS oder einer VM mit 1 GB.
- Blöcke eines Teils, für den keine Daten mehr kommen, werden nach zwei Minuten geschrieben. Stoppen, Verschieben oder Umbenennen eines Torrents und das Beenden von Rookparcel schreiben vorher alles.
- **Wird Rookparcel beendet oder stürzt es ab**, geht verloren, was im Cache war (höchstens seine Größe). Beschädigt wird nichts: Ein Teil gilt erst als geladen, wenn er geschrieben ist, und die verlorenen Blöcke fallen beim nächsten Start durch die Prüfung und werden erneut geladen.

Unter **Festplatten-Warteschlange und Dateien**:

| Einstellung | Bedeutung | Standard |
|---|---|---|
| **Schreibwarteschlange (kB):** | Wie viele heruntergeladene Daten auf das Schreiben auf die Festplatte warten dürfen; darüber hört Rookparcel auf, von Peers zu lesen, bis die Festplatte aufgeholt hat. Werte unter 4 MB gelten als 4 MB. | 1024 |
| **Höchstzahl offener Dateien:** | Die höchste Zahl gleichzeitig offen gehaltener Dateien; andere werden geschlossen und bei Bedarf wieder geöffnet. Erhöhen Sie sie, wenn viele Torrents oder Dateien gleichzeitig beschäftigt sind. | 40 |
| **Festplatten-E/A-Threads (ab dem nächsten Start):** | Die Threads, die Torrent-Daten lesen und schreiben. | 10 |
| **Hash-Threads (nicht verwendet):** | Aus Kompatibilitätsgründen beibehalten; diese Version nutzt es nicht. Prüfungen laufen eine je Laufwerk, eingestellt auf der Seite „Gaming“. | |

Ist **Speicherplatz für alle Dateien vorab belegen** nicht angehakt ([oben](#dateien-vorab-belegen)), wird eine Datei angelegt, wenn die ersten Daten für sie eintreffen, und unter Windows wird sie als Sparse-Datei (dünn besetzt) markiert, sodass ein Schreiben nahe ihrem Ende NTFS nicht dazu bringt, den Teil davor mit Nullen zu füllen.

## Im GTK-Fenster und in der Web-UI

- **GTK-Fenster** (Linux, BSD), **macOS** und die **Web-UI**: **An unvollständige Dateien .!ut anhängen** und **Speicherplatz für alle Dateien vorab belegen** stehen auch auf der Seite „Allgemein“ unter **Beim Herunterladen**. Das Kästchen ist unter FreeBSD grau, und in der Web-UI, wenn Rookparcel unter Windows oder FreeBSD läuft.
- **macOS-App**: dieselben Seiten und Einstellungen; Einstellungen gelten sofort, ohne **OK** ([Einstellungen im Überblick](Einstellungen-im-Überblick#unterschiede-unter-macos)).
- **GTK-Fenster** (Linux, BSD): dieselben Seiten „Ordner“, „Festplatten-Cache“ und „Gaming“. Laufwerkstypen werden auch unter Linux, macOS und FreeBSD erkannt, jeweils mit den Methoden des Systems.
- **Web-UI**: dieselben Seiten unter **Einstellungen**, mit **Festplatten-Cache** unter **Erweitert** und den Festplatteneinstellungen auf **Gaming**. Ordner sind dort Ordner auf dem Computer, auf dem Rookparcel läuft, nicht die des Browsers.
- **rookparcel-nox**: `--save DIR` legt den Download-Ordner fest und `--move-on-complete DIR` verschiebt fertige Torrents; die übrigen Einstellungen finden Sie in den Einstellungen der Web-UI.

## Verwandte Seiten

- [Warteschlange und Seeding](Warteschlange-und-Seeding)
- [Wo Rookparcel seine Dateien ablegt](Wo-Rookparcel-seine-Dateien-ablegt) (Einstellungen und Torrent-Zustand, nicht Downloads)
- [Torrents verwalten](Torrents-verwalten)
- [Einstellungen im Überblick](Einstellungen-im-Überblick)
