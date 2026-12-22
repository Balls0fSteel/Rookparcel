*Dies ist eine Übersetzung der englischen Seite [Auto shutdown](Auto-shutdown). Maßgeblich ist die englische Seite.*

# Automatisch herunterfahren

„Automatisch herunterfahren“ beendet Rookparcel oder versetzt den Computer in den Standby, in den Ruhezustand oder fährt ihn herunter, sobald Ihre Torrents fertig sind. Diese Seite beschreibt die Auswahlmöglichkeiten, was als „fertig“ zählt, und den Countdown, bevor es handelt.

## Auswählen, was passiert

Öffnen Sie **Optionen > Automatisch herunterfahren** und wählen Sie einen Eintrag:

| Eintrag | Was passiert, wenn die Arbeit erledigt ist |
|---|---|
| **Deaktiviert** | Nichts. Das ist der Standard. |
| **Beenden, wenn die Downloads abgeschlossen sind** | Rookparcel beendet sich, sobald kein gestarteter Torrent mehr herunterlädt. |
| **Beenden, wenn alles abgeschlossen ist** | Rookparcel beendet sich, sobald kein gestarteter Torrent mehr herunterlädt oder seedet. |
| **Standby, wenn die Downloads abgeschlossen sind** | Der Computer geht in den Standby (Energiesparmodus), sobald die Downloads erledigt sind. |
| **Standby, wenn alles abgeschlossen ist** | Dasselbe, sobald nichts mehr herunterlädt oder seedet. |
| **Ruhezustand, wenn die Downloads abgeschlossen sind** | Der Computer geht in den Ruhezustand, sobald die Downloads erledigt sind. |
| **Ruhezustand, wenn alles abgeschlossen ist** | Dasselbe, sobald nichts mehr herunterlädt oder seedet. |
| **Herunterfahren, wenn die Downloads abgeschlossen sind** | Der Computer fährt herunter, sobald die Downloads erledigt sind. |
| **Herunterfahren, wenn alles abgeschlossen ist** | Dasselbe, sobald nichts mehr herunterlädt oder seedet. |

![Das Menü „Optionen > Automatisch herunterfahren“](images/auto-shutdown.png)

Der gewählte Eintrag hat ein Häkchen daneben. Standby oder Ruhezustand sind grau, wenn Windows sie auf diesem Computer nicht anbietet (zum Beispiel bei ausgeschaltetem Ruhezustand).

Die Wahl gilt nur für diesen Lauf: Jeder Start von Rookparcel beginnt bei **Deaktiviert**, und nachdem es gehandelt hat, steht es wieder auf **Deaktiviert**.

## Wenn ein bestimmter Download abgeschlossen ist

Um stattdessen auf einen einzelnen Torrent zu warten, klicken Sie ihn mit der rechten Maustaste an, solange er noch nicht fertig ist, und wählen Sie **Erweitert > Wenn dieser Download abgeschlossen ist** und dann **Rookparcel beenden**, **Standby**, **Ruhezustand** oder **Herunterfahren**. Was die anderen Torrents tun, spielt keine Rolle. Dazu muss genau ein Torrent ausgewählt sein; bei mehreren oder einem fertigen Torrent sind die Einträge grau (im GTK-Fenster fehlt das Untermenü).

- Es gibt immer nur eine Wahl: Ein gewählter Torrent ersetzt den Eintrag unter **Optionen > Automatisch herunterfahren** und jeden zuvor gewählten Torrent, und umgekehrt.
- Solange ein Torrent gewählt ist, zeigt **Optionen > Automatisch herunterfahren** ihn als zusätzliche markierte Zeile, etwa „Herunterfahren nach Abschluss: ubuntu.iso“. Mit **Deaktiviert** dort oder im Untermenü des Torrents sagen Sie es ab.
- Der Torrent fällt in der Liste auf: Alle zwei Sekunden wird sein Symbol zu einem roten Ein/Aus-Symbol und sein **Status** zu „Herunterfahren nach Abschluss“, dann wechselt beides zurück. Sind Animationen im System ausgeschaltet, bleibt das Ein/Aus-Symbol stehen und **Status** zeigt beide Texte. In der Web-Oberfläche bleibt das Ein/Aus-Symbol immer stehen. *Neu in 1.3.64.*
- Ist der Torrent gestoppt oder fehlerhaft oder wird er geprüft oder verschoben, geschieht nichts: „Automatisch herunterfahren“ wartet weiter, bis der Download abgeschlossen ist.
- Wird der Torrent entfernt, steht „Automatisch herunterfahren“ auf **Deaktiviert**.

Die Statusleiste zeigt die aktuelle Wahl, egal in welchem Menü sie getroffen wurde.

*Neu in 1.3.62.*

## Was als fertig zählt

**Downloads abgeschlossen** wartet auf jeden gestarteten Torrent, der noch nicht fertig heruntergeladen ist: laufende, erzwungene oder eingereihte, auch einen, der gerade geprüft wird, die Dateiliste eines Magnet-Links holt oder vom Zeitplaner zurückgehalten wird. Ein Torrent, dessen gewünschte Dateien alle fertig sind, zählt als fertig, auch wenn übersprungene Dateien übrig sind.

**Alles abgeschlossen** wartet zusätzlich auf jeden gestarteten Torrent, der seedet oder zum Seeden eingereiht ist. Ein Seed ist abgeschlossen, wenn ihn sein [Seeding-Ziel](Warteschlange-und-Seeding#seeding-ziel) stoppt. Ein Seed ohne wirksames Ziel (das Kästchen des Ziels unter Einstellungen > Warteschlange ist zunächst aus) oder ein erzwungen gestarteter seedet weiter und hält das Herunterfahren zurück; setzen Sie also ein Ziel in Kraft, bevor Sie einen „Alles“-Eintrag wählen.

In beiden Fällen gilt:

- Ein gestoppter oder angehaltener Torrent oder einer mit einem Fehler zählt nicht: Er wartet auf Sie. Ein Torrent, der gehalten wird, weil sein Laufwerk oder Ordner fehlt, hat ebenfalls einen Fehler ([Datenträger und Speicher](Datenträger-und-Speicher#wenn-ein-laufwerk-oder-eine-freigabe-fehlt)).
- Ein Torrent, dessen Dateien verschoben werden, zählt als Arbeit, bis die Verschiebung beendet ist.
- „Automatisch herunterfahren“ handelt erst, nachdem es Arbeit gesehen hat, während der Eintrag gewählt war. Wählen Sie ihn, wenn nichts mehr zu tun ist, wartet es auf den nächsten Download, statt sofort zu handeln.

## Der Countdown

Ist die Arbeit erledigt, erscheint über allen Fenstern ein kleines Fenster **Automatisch herunterfahren**, auch wenn Rookparcel im Infobereich versteckt ist. Es sagt, was abgeschlossen ist, und zählt von 30 Sekunden herunter, zum Beispiel:

> Alle Downloads sind abgeschlossen.
> Der Computer wird in 0:30 heruntergefahren.

- Klicken Sie auf **Abbrechen** (oder drücken Sie <kbd>Esc</kbd>), um es abzusagen. „Automatisch herunterfahren“ steht dann auf **Deaktiviert**.
- Sind die Fenster durch eine PIN gesperrt ([Rookparcel sperren](Rookparcel-sperren)), wird der Countdown trotzdem angezeigt, sodass Sie ihn abbrechen können.
- Trifft während des Countdowns neue Arbeit ein, etwa ein RSS-Download, schließt sich der Countdown und wartet, bis auch diese Arbeit erledigt ist; dann beginnt wieder ein voller Countdown.
- Ist die Zeit abgelaufen, handelt es.

Der Reiter **Protokoll** hält jeden Schritt fest: „Automatisch herunterfahren: erledigt, ... in 30 s“, „Automatisch herunterfahren: abgebrochen, jetzt deaktiviert“, „Automatisch herunterfahren: neue Aufgaben, der Countdown wartet, bis sie erledigt sind“.

Hat „Automatisch herunterfahren“ Rookparcel beendet oder den Computer heruntergefahren, meldet das Protokoll dies einmal beim nächsten Start, mit der Uhrzeit und der Wahl, die dazu führte.

## Wie jede Aktion ausgeführt wird

- **Beenden**: Rookparcel beendet sich wie mit **Datei > Beenden** und speichert dabei die Torrent-Liste und den Fortschritt.
- **Herunterfahren**: Rookparcel beendet sich zuerst auf dieselbe Weise, bittet dann Windows, herunterzufahren und auszuschalten. Windows wird nicht gezwungen: Ein Programm mit ungespeicherter Arbeit kann das Herunterfahren trotzdem aufhalten.
- **Standby** und **Ruhezustand**: Rookparcel speichert zuerst die Torrent-Liste und den Fortschritt und versetzt dann den Computer in den Schlaf. Es läuft weiter und macht weiter, wenn der Computer aufwacht. „Automatisch herunterfahren“ steht dann auf **Deaktiviert**.

Lehnt Windows ab, sagt eine Meldung das, etwa „Der Computer konnte nicht heruntergefahren werden:“ mit dem Grund. Bei einem Windows-Konto, das den Computer nicht herunterfahren darf, sind **Herunterfahren**, **Standby** und **Ruhezustand** grau.

## Im GTK-Fenster, unter macOS und in rookparcel-nox

- **GTK-Fenster** (Linux, BSD): dasselbe Menü **Optionen > Automatisch herunterfahren** und derselbe Countdown. Standby, Ruhezustand und Herunterfahren laufen über den Login-Manager des Systems (systemd-logind), der nach Ihrem Passwort fragen kann. Rookparcel sagt das dann schon bei der Auswahl: Ist niemand da, um das Passwort einzugeben, bleibt der Computer eingeschaltet. Wo er fehlt (die BSDs, ein System ohne systemd) oder eine Aktion nicht erlaubt, sind diese Einträge grau, und nur die Einträge zum Beenden bleiben übrig.
- **macOS**: dasselbe Menü **Optionen > Automatisch herunterfahren** und derselbe Countdown. Standby und Herunterfahren bitten macOS um den Ruhezustand oder das Herunterfahren wie das Apple-Menü, mit Apple Events an das „loginwindow“ des Systems. Wenn Sie eine der Aktionen zum ersten Mal auswählen, fragt macOS möglicherweise, ob Rookparcel „loginwindow“ steuern darf; klicken Sie auf **OK**. Haben Sie abgelehnt, erlauben Sie es unter **Systemeinstellungen > Datenschutz & Sicherheit > Automation**. Die Einträge für den Ruhezustand sind grau: macOS hat keinen eigenen Ruhezustand, um ihn anzufordern. *Die native macOS-App ist neu in 1.2.19.*
- **Web-UI**: Klicken Sie einen Torrent mit der rechten Maustaste an und wählen Sie **Erweitert > Wenn dieser Download abgeschlossen ist**. Die Statusleiste zeigt die Auswahl, und jede geöffnete Seite zeigt den Countdown mit **Abbrechen**. Die Aktion betrifft den Computer, auf dem Rookparcel läuft, nicht den mit dem Browser. In der Web-UI des Windows-Programms ist es dieselbe Auswahl wie im Fenster. In der Web-UI von rookparcel-nox wird eine Aktion nur angeboten, wenn das System sie ohne Passwort erlaubt: Standby, Ruhezustand und Herunterfahren brauchen systemd unter Linux oder ein Windows-Konto, das den Computer herunterfahren darf; sonst, auch in Docker, wird nur das Beenden angeboten. *Neu in 1.3.63.*
- **rookparcel-nox**: Starten Sie es mit `--exit-when-done downloads` oder `--exit-when-done all`, um sich, mit gespeichertem Zustand, zu beenden, sobald nichts mehr herunterlädt, oder sobald nichts mehr herunterlädt oder seedet. Es wartet, bis zuvor etwas gelaufen ist, wie das Menü, und beendet sich einige Sekunden nach Abschluss der Arbeit. Diese Option versetzt den Computer nie in den Schlaf und fährt ihn nie herunter. Siehe [rookparcel-nox betreiben](rookparcel-nox-betreiben).

## Verwandte Seiten

- [Warteschlange und Seeding](Warteschlange-und-Seeding)
- [Geschwindigkeitsbegrenzung und Zeitplan](Geschwindigkeitsbegrenzung-und-Zeitplan)
- [Infobereich, Benachrichtigungen und Autostart](Infobereich-Benachrichtigungen-und-Autostart)
