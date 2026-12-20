*Dies ist eine Übersetzung der englischen Seite [Backing up and moving Rookparcel](Backing-up-and-moving-Rookparcel). Maßgeblich ist die englische Seite.*

# Rookparcel sichern und umziehen

Diese Seite erklärt, wie Sie die Einstellungen und die Torrent-Liste von Rookparcel in einer einzigen Datei sichern und wieder zurückholen: nach einer Neuinstallation, auf einem anderen Computer, zwischen Windows, Linux und macOS oder zwischen der Microsoft-Store-Version und der normalen Windows-Version. Ihre heruntergeladenen Dateien gehören nicht dazu; sie bleiben, wo Sie sie gespeichert haben.

*Neu in 1.3.54; noch nicht in einer veröffentlichten Version.*

## Was eine Sicherung enthält

Eine Sicherung ist eine einzelne ZIP-Datei. Sie enthält für das exportierte Profil:

- die Einstellungen, einschließlich der [Einstellungen](Einstellungen-im-Überblick) und der eigenen Optionen des Fensters;
- die Torrent-Liste: zu jedem Torrent seine `.torrent`-Informationen, seinen Zustand (Fortschritt, Dateipriorität, gestoppt oder laufend, Limits, Tracker, Label und Tags, Position in der Warteschlange) und den Ort seiner Dateien;
- die Feeds und Filter von [Downloads per RSS](Downloads-per-RSS);
- die Fernverbindungen ([Fernsteuerung](Fernsteuerung));
- Ihre eigenen Web-UI-Themes und Ihre eigene IP-Filterdatei, wenn es die Standarddatei ist;
- die Statistik (**Hilfe > Statistik**) und den täglichen Verlauf des [Übertragungslimits](Übertragungslimit).

Nicht enthalten sind:

- die heruntergeladenen Dateien selbst;
- Zwischenspeicher, die Rookparcel neu anlegt (der DHT-Zustand, die GeoIP-Daten, heruntergeladene Sperrlisten und Tracker-Listen);
- Dateien, die nur zum laufenden Programm gehören (die Sperrdatei);
- Ihre anderen [Profile](Profile) und die Dateien von `rookparcel-nox`. Der Export gilt für das Profil, in dem Sie ihn ausführen.

## Eine Sicherung exportieren

1. Wählen Sie **Datei > Export/Import > Sicherung exportieren...**.
2. Entscheiden Sie über **Passwörter und Schlüssel einschließen**. Das Kästchen ist standardmäßig aus. Wenn es angekreuzt ist, stehen Passwörter und Schlüssel (zum Beispiel das Web-UI-Passwort, die Passwörter der Fernverbindungen und der Schlüssel des Such-Helfers) im Klartext in der ZIP-Datei: Jeder, der die Datei hat, kann sie lesen, bewahren Sie sie also sicher auf. Ist es aus, geben Sie sie nach dem Import neu ein.
3. Klicken Sie auf **Speichern...**, wählen Sie einen Ordner und einen Dateinamen und bestätigen Sie. Die Datei heißt etwa `Rookparcel-backup-<Profil>-<Datum>.zip`.
4. Rookparcel sichert zuerst den Zustand der Torrents („Der Zustand der Torrents wird gespeichert ...“) und schreibt dann die ZIP-Datei. Eine Meldung nennt, wie viele Torrents gespeichert wurden und wohin.

Der Export hält nichts an und ändert nichts: Rookparcel läuft weiter.

### Die Dateien in der ZIP-Datei sind Text

Die ZIP-Datei besteht aus reinen Textdateien, die Sie mit jedem Texteditor öffnen und bearbeiten können; eine Sicherung lässt sich also leicht prüfen oder reparieren. Die Datei `README.txt` in der ZIP-Datei erklärt (auf Englisch), was jede Datei ist und wie man sie bearbeitet. Die wichtigsten Teile:

| In der ZIP-Datei | Was es ist |
|---|---|
| `rookparcel-backup.ini` | was die Sicherung ist: ihre Version, das System und die Rookparcel-Version, aus der sie stammt, die Zahl der Torrents |
| `README.txt` | eine Anleitung zu den übrigen Dateien (auf Englisch) |
| `settings/` | die Einstellungen, RSS-Feeds, Fernverbindungen, Themes |
| `library/` | die Statistik und der Verlauf des Übertragungslimits |
| `torrents/` | zu jedem Torrent eine `.torrent`-Datei und eine kurze Textdatei mit seinem Zustand |

Wenn Sie eine Datei bearbeiten, bemerkt Rookparcel das beim Import und sagt es, importiert sie aber trotzdem, solange die Datei gültig ist.

## Eine Sicherung importieren

1. Wählen Sie **Datei > Export/Import > Sicherung importieren...**.
2. Wählen Sie unter **Wo befindet sich die Sicherung?**, wo sie liegt:
   - **Eine Sicherungsdatei (.zip)**, von Rookparcel unter Windows, Linux oder macOS erstellt;
   - **Die Microsoft Store-Version von Rookparcel auf diesem Computer**, nur in der normalen Windows-Version und nur, wenn die Dateien der Store-Version vorhanden sind (siehe [Die Microsoft-Store-Version](#die-microsoft-store-version) unten);
   - in der Store-Version **Die normale Windows-Version (mit Setup installiert oder aus der .zip-Datei)** oder **Anderer Computer oder anderes System**: Sie zeigen Anweisungen, wie Sie zuerst exportieren.
3. Klicken Sie auf **Sicherung auswählen...** und wählen Sie die ZIP-Datei.
4. Rookparcel prüft jede Datei darin. Ist die Sicherung in Ordnung, sehen Sie, was sie ist („Erstellt von Rookparcel ... unter ..., die Einstellungen und ... Torrents“), und eventuelle Warnungen, zum Beispiel eine von Hand bearbeitete Datei oder Passwörter, die nicht gesichert wurden und die Sie neu eingeben. Lesen Sie sie und fahren Sie dann fort.
5. Stammt die Sicherung von einem anderen System oder von einem Laufwerk, das jetzt nicht angeschlossen ist, folgt eine Seite zu ihren Ordnern. Die Speicherordner der Sicherung stehen unter **In der Sicherung**; wählen Sie für jeden unter **Auf diesem Computer** mit **Durchsuchen...** einen Ordner. Die Ordner darin folgen. Bei einem Ordner desselben Systems, der nur gerade fehlt, behält Rookparcel ihn, wenn Sie keinen anderen wählen.
6. Wählen Sie unter **Wie soll importiert werden?** einen von drei Wegen und klicken Sie auf **Importieren**:

| Auswahl | Was sie tut |
|---|---|
| **Torrents zur Liste hinzufügen** | Fügt die Torrents der Sicherung hinzu. Die Einstellungen dieses Profils bleiben, wie sie sind. Torrents, die schon in der Liste sind, bleiben außen vor. |
| **Neues Profil daraus erstellen** | Erstellt ein neues [Profil](Profile) mit den Einstellungen und Torrents der Sicherung und startet es in einem eigenen Fenster. Dieses Profil bleibt, wie es ist. Das neue finden Sie unter **Datei > Profile**. |
| **Dieses Profil ersetzen** | Ersetzt die Einstellungen und die Torrent-Liste dieses Profils durch die der Sicherung. Rookparcel startet dazu neu. Was dieses Profil jetzt hat, bleibt in einem Ordner namens `before-restore-<Datum und Uhrzeit>` neben den neuen Dateien erhalten (unter Windows liegen die alten Dateien der Torrent-Liste in `state\before-restore-<Datum und Uhrzeit>`). |

7. Rookparcel bittet Sie um Bestätigung und zeigt die Ordner, in denen die Dateien der Torrents erwartet werden. Nach dem Import prüft Rookparcel die Torrents anhand ihrer Dateien, bevor sie fortgesetzt werden, wie nach jedem Import: Große Torrents zeigen eine Weile **Überprüfung** an.

Kann das Ersetzen des Profils nicht abgeschlossen werden (zum Beispiel weil ein Programm eine Datei festhält), sagt Rookparcel das beim nächsten Start und ändert nichts weiter, bis es fertig ist. Schließen Sie, was die Dateien festhalten könnte (einen Dateimanager, eine Sicherungs- oder Virenprüfung), und starten Sie Rookparcel erneut. Nach einer Wiederherstellung nennt Rookparcel den Ordner mit den Dateien von vorher.

## Wenn ein Import abgelehnt wird

Rookparcel prüft die ganze Sicherung, bevor es etwas ändert. Ist eine Datei beschädigt oder ergibt sie keinen Sinn, wird der Import abgelehnt und **nichts wird geändert**. Ein Bericht nennt jedes Problem mit der Datei, der Zeile, der Zeile selbst und dem, was erwartet wurde.

1. Klicken Sie auf **Bericht kopieren**, um den Bericht zu kopieren.
2. Öffnen Sie die im Bericht genannte Datei der ZIP-Datei und korrigieren Sie die Zeile mit einem beliebigen Texteditor. Wenn Sie unsicher sind, geben Sie den Bericht und die Datei jemandem oder einem KI-Assistenten und bitten Sie um die korrigierten Zeilen. `README.txt` in der ZIP-Datei beschreibt das Format.
3. Legen Sie die korrigierte Datei wieder in die ZIP-Datei und führen Sie **Sicherung importieren...** erneut aus.

Bewahren Sie eine Kopie der ursprünglichen ZIP-Datei auf, bis der Import klappt.

## Auf einen anderen Computer umziehen

1. Wählen Sie auf dem alten Computer **Datei > Export/Import > Sicherung exportieren...** und speichern Sie die ZIP-Datei. Kreuzen Sie **Passwörter und Schlüssel einschließen** nur an, wenn Sie sie nicht neu eingeben wollen und die Datei sicher aufbewahren.
2. Installieren Sie Rookparcel auf dem neuen Computer ([Rookparcel installieren](Rookparcel-installieren)).
3. Kopieren Sie die ZIP-Datei hinüber (USB-Stick, Netzwerkordner, E-Mail) und kopieren Sie auch Ihre heruntergeladenen Dateien.
4. Wählen Sie auf dem neuen Computer **Datei > Export/Import > Sicherung importieren...** und folgen Sie den Schritten oben. Wählen Sie **Dieses Profil ersetzen**, damit das neue Rookparcel dem alten gleicht, oder **Torrents zur Liste hinzufügen**, um dessen Einstellungen zu behalten.

Sicherungen von Windows, Linux und macOS lassen sich untereinander verwenden. Unterscheidet sich das System oder sind die Ordner auf dem neuen Computer nicht dieselben, können Sie auf der Ordnerseite für jeden Speicherordner den neuen Ort angeben. Legen Sie die Downloads vorher dort ab, sonst haben die Torrents nichts zu prüfen.

Für eine Kopie, die das System nie wechselt, funktioniert auch das Kopieren des ganzen Einstellungsordners ([Wo Rookparcel seine Dateien ablegt](Wo-Rookparcel-seine-Dateien-ablegt#sichern)); ein [portabler](Wo-Rookparcel-seine-Dateien-ablegt#portabler-modus) Ordner wird durch Kopieren umgezogen.

## Die Microsoft-Store-Version

Erstellt die Microsoft-Store-Version das Profil zuerst, hat sie eigene Einstellungen und eine eigene Torrent-Liste. Lief zuerst die normale Windows-Version, kann die Store-App auch vorhandene Dateien sehen. Windows löscht bei der Deinstallation den privaten Ordner der Store-App unter `%LOCALAPPDATA%\Packages\...\LocalCache\Roaming\Rookparcel`. **Exportieren Sie eine Sicherung, bevor Sie sie deinstallieren**, sonst sind die Einstellungen und die Torrent-Liste weg. Ihre heruntergeladenen Dateien bleiben, wo sie sind.

Um zwischen den beiden Versionen zu wechseln:

- **Von der normalen Version in die Store-Version:** Wählen Sie in der normalen Version **Datei > Export/Import > Sicherung exportieren...**. Wählen Sie in der Store-Version **Datei > Export/Import > Sicherung importieren...** und die ZIP-Datei. Wenn Sie **Die normale Windows-Version (mit Setup installiert oder aus der .zip-Datei)** wählen, erklärt die Store-Version diese Schritte.
- **Von der Store-Version in die normale Version, auf demselben Computer:** Schließen Sie zuerst die Store-Version (auch im Infobereich). Wählen Sie dann in der normalen Version **Datei > Export/Import > Sicherung importieren...** und **Die Microsoft Store-Version von Rookparcel auf diesem Computer**. Eine ZIP-Datei ist nicht nötig: Rookparcel liest die Dateien der Store-Version direkt und ändert sie nicht. Hat die Store-Version mehrere Profile, wählen Sie das **Profil**.
- **Von der Store-Version auf einen anderen Computer:** Exportieren Sie wie oben eine ZIP-Datei.

Wählen Sie **Dieses Profil ersetzen**, damit eine Version zur Kopie der anderen wird, oder **Torrents zur Liste hinzufügen**, um die eigenen Einstellungen der Version zu behalten.

## Wofür es noch keine Sicherung gibt

Die Weboberfläche und `rookparcel-nox` haben noch keinen Export und keinen Import. Kopieren Sie dafür den Einstellungsordner ([Wo Rookparcel seine Dateien ablegt](Wo-Rookparcel-seine-Dateien-ablegt)).

## Auf anderen Systemen

Das Menü ist im GTK-Fenster (Linux und die BSDs) und in der macOS-App dasselbe: **Datei > Export/Import**. Assistenten und Dialoge folgen dem Aussehen des jeweiligen Systems.
