*Dies ist eine Übersetzung der englischen Seite [Keyboard shortcuts](Keyboard-shortcuts). Maßgeblich ist die englische Seite.*

# Tastenkürzel

Diese Seite listet die Tastenkürzel der Windows-Version von Rookparcel auf, dann die der GTK-Version, der macOS-App und der Weboberfläche. Die meisten stehen auch neben ihren Menüeinträgen.

## Hauptfenster (Windows)

| Tasten | Was sie bewirken |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>O</kbd> | **Datei > Torrent hinzufügen...** |
| <kbd>Ctrl</kbd>+<kbd>U</kbd> | **Datei > Torrent von URL hinzufügen...** (ein Magnet-Link oder eine Webadresse in der Zwischenablage wird eingetragen) |
| <kbd>Ctrl</kbd>+<kbd>N</kbd> | **Datei > Neuen Torrent erstellen...** |
| <kbd>Ctrl</kbd>+<kbd>P</kbd> | **Optionen > Einstellungen** |
| <kbd>Ctrl</kbd>+<kbd>G</kbd> | **Optionen > Einrichtungsassistent** |
| <kbd>Ctrl</kbd>+<kbd>L</kbd> | **Datei > Rookparcel sperren**: blendet alle Rookparcel-Fenster aus, bis die Sperr-PIN eingegeben wird (siehe [Rookparcel sperren](Rookparcel-sperren)) |
| <kbd>Ctrl</kbd>+<kbd>F</kbd> | Wechselt zum Suchfeld in der Symbolleiste (wenn die Symbolleiste angezeigt wird). In der Registerkarte „Dateien“ wechselt es stattdessen zum Filterfeld dieser Registerkarte. |
| <kbd>Ctrl</kbd>+<kbd>A</kbd> | Wählt alle Torrents in der Liste aus. In der Registerkarte „Dateien“ wählt es die Dateien aus, die der Filter anzeigt. |
| <kbd>Ctrl</kbd>+<kbd>S</kbd> | Die ausgewählten Torrents **Starten** |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd> | Die ausgewählten Torrents **Anhalten** |
| <kbd>Ctrl</kbd>+<kbd>T</kbd> | Die ausgewählten Torrents **Stoppen** |
| <kbd>Del</kbd> | Die ausgewählten Torrents **Entfernen** |
| <kbd>Shift</kbd>+<kbd>Del</kbd> | **Entfernen und > Daten löschen**: entfernt die Torrents und löscht ihre Dateien |
| <kbd>Enter</kbd> | **Eigenschaften** der ausgewählten Torrents (in der Torrent-Liste) |
| <kbd>Shift</kbd>+<kbd>F10</kbd> oder die Menütaste | Öffnet das Kontextmenü (Rechtsklick) unter der Zeile mit dem Fokus |
| <kbd>Alt</kbd>+<kbd>F4</kbd> | Schließt das Fenster. Ist **Beim Schließen in den Infobereich** eingeschaltet (die Vorgabe), läuft Rookparcel im Infobereich weiter. |

Ist in den Einstellungen **Löschen von Torrents bestätigen** eingeschaltet, fragen <kbd>Del</kbd> und <kbd>Shift</kbd>+<kbd>Del</kbd> vorher nach. **Datei > Beenden** hat kein Tastenkürzel; siehe [Infobereich, Benachrichtigungen und Autostart](Infobereich-Benachrichtigungen-und-Autostart).

*<kbd>Ctrl</kbd>+<kbd>G</kbd> und der Einrichtungsassistent sind neu in 1.1.62, das Filterfeld der Registerkarte „Dateien“ in 1.1.56 und <kbd>Ctrl</kbd>+<kbd>L</kbd> in 1.2.54.*

Dazu passende Mauskürzel:

- Ein Doppelklick auf einen abgeschlossenen Torrent öffnet seinen Ordner; ein Doppelklick auf einen noch nicht abgeschlossenen öffnet die **Eigenschaften**.
- In der Registerkarte „Dateien“ öffnet ein Doppelklick auf eine Datei oder <kbd>Enter</kbd> auf ihr die Datei.

Im Ordnerbaum der Registerkarte „Dateien“ öffnet <kbd>Right</kbd> oder <kbd>+</kbd> den Ordner mit dem Fokus, und <kbd>Left</kbd> oder <kbd>-</kbd> schließt ihn; bei einer Datei oder einem geschlossenen Ordner springt <kbd>Left</kbd> zum übergeordneten Ordner. In der Torrent-Liste und in den Detail-Registerkarten wählt die Eingabe der ersten Buchstaben eines Namens die nächste Zeile aus, deren Name damit beginnt, wie im Explorer; warten Sie eine Sekunde, um neu zu beginnen. *Die Ordnertasten und die Buchstabeneingabe sind neu in 1.2.21.*

In der kommenden Windows-Version erreichen Sie **Allgemein** mit der Tabulatortaste. Wechseln Sie mit den Pfeiltasten zwischen den Feldern. Strg+C kopiert den aktuellen Wert, Strg+Umschalt+C alle nicht leeren Felder mit ihren Bezeichnungen.

## Das Suchfeld und das Filterfeld der Registerkarte „Dateien“

| Tasten | Im Suchfeld der Symbolleiste | Im Filterfeld der Registerkarte „Dateien“ |
|---|---|---|
| <kbd>Escape</kbd> | Leert das Feld und wechselt zur Torrent-Liste | Leert das Feld und wechselt zur Dateiliste |
| <kbd>Enter</kbd> | Ist **Torrents filtern** gewählt, wechselt es zur Liste. Ist eine Suchquelle gewählt, durchsucht es diese. | Wechselt zur Dateiliste |
| <kbd>Ctrl</kbd>+<kbd>A</kbd> | Markiert den Text des Felds | Markiert den Text des Felds (ebenso <kbd>Ctrl</kbd>+<kbd>F</kbd>) |
| <kbd>Alt</kbd>+<kbd>Down</kbd> | Öffnet das Dropdown-Menü des Felds (Quellen, **Quellen verwalten...**) | |

Solange Sie in eines der beiden Felder tippen, bearbeiten <kbd>Del</kbd> und <kbd>Ctrl</kbd>+<kbd>A</kbd> den Text, nicht die Liste. Siehe [Torrents suchen](Torrents-suchen) und [Torrent-Details und Dateien](Torrent-Details-und-Dateien).

## Fenster „Neuen Torrent hinzufügen“

In der Dateiliste des Fensters „Neuen Torrent hinzufügen“:

| Tasten | Was sie bewirken |
|---|---|
| <kbd>Space</kbd> | Setzt oder entfernt das Häkchen bei den ausgewählten Dateien und Ordnern |
| <kbd>Right</kbd> oder <kbd>+</kbd> | Öffnet den Ordner mit dem Fokus |
| <kbd>Left</kbd> oder <kbd>-</kbd> | Schließt den Ordner mit dem Fokus; bei einer Datei oder einem geschlossenen Ordner springt <kbd>Left</kbd> zum übergeordneten Ordner |
| <kbd>Enter</kbd> | Öffnet oder schließt den Ordner mit dem Fokus |
| Buchstaben | Wählen die nächste Zeile aus, deren Name damit beginnt |
| <kbd>Ctrl</kbd>+<kbd>F</kbd> | Wechselt zum Feld **Dateien filtern** über der Liste, mit markiertem Text |

Im Filterfeld wechselt <kbd>Enter</kbd> zur Liste, und <kbd>Escape</kbd> leert das Feld; ist das Feld leer, schließt <kbd>Escape</kbd> das Fenster wie **Abbrechen**. *Das Filterfeld und die Buchstabeneingabe sind neu in 1.2.21.*

Siehe [Torrents hinzufügen](Torrents-hinzufügen).

## Einstellungen und andere Fenster

| Tasten | Was sie bewirken |
|---|---|
| <kbd>F1</kbd> in den Einstellungen | Zeigt die Hilfe zur Einstellung mit dem Fokus neben ihr und im Hilfebereich unter den Seiten |
| <kbd>Escape</kbd> | Schließt einen Dialog wie **Abbrechen**. Im Einrichtungsassistenten ist es **Überspringen**. |
| <kbd>Tab</kbd>, <kbd>Enter</kbd>, <kbd>Escape</kbd> im Fenster „Torrents suchen“ | Wechseln zwischen seinen Bedienelementen, betätigen das Element mit dem Fokus, schließen das Fenster |

Die Hilfe in den Einstellungen erscheint auch als Tooltip, wenn Sie auf eine Einstellung zeigen. Im Hauptfenster wird ein Menüeintrag oder eine Symbolleistenschaltfläche, auf die Sie zeigen, in der Statusleiste beschrieben. *Diese Hilfetexte sind neu in 1.1.57.*

Siehe [Einstellungen im Überblick](Einstellungen-im-Überblick).

## Menütasten

Jedes Menü ist mit <kbd>Alt</kbd> und dem unterstrichenen Buchstaben erreichbar, wie in anderen Windows-Programmen: <kbd>Alt</kbd>+<kbd>D</kbd> für **Datei**, <kbd>Alt</kbd>+<kbd>O</kbd> für **Optionen**, <kbd>Alt</kbd>+<kbd>H</kbd> für **Hilfe**, danach der unterstrichene Buchstabe eines Eintrags.

In der kommenden Version öffnen Sie **Export/Import** mit <kbd>Alt</kbd>+<kbd>D</kbd>, dann <kbd>X</kbd>. Mit <kbd>E</kbd> exportieren Sie eine Sicherung, mit <kbd>I</kbd> importieren Sie eine.

## Zeitplaner und Screenreader

Aktivieren Sie in der kommenden Desktop-Version oder Weboberfläche den Zeitplaner unter **Einstellungen > Zeitplaner**. Mit <kbd>Tab</kbd> gelangen Sie zur Tabelle. Wählen Sie mit den Pfeiltasten eine Stunde aus. <kbd>Pos1</kbd> und <kbd>Ende</kbd> springen zur ersten bzw. letzten Stunde des Tages. Die <kbd>Leertaste</kbd> wechselt den Modus. Screenreader können Tag, Uhrzeit und Modus vorlesen.

## GTK-Version (Linux, BSD)

Die GTK-Version hat diese Tastenkürzel:

| Tasten | Was sie bewirken |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>O</kbd> | **Torrent hinzufügen...** |
| <kbd>Ctrl</kbd>+<kbd>U</kbd> | **Torrent von URL hinzufügen...** |
| <kbd>Ctrl</kbd>+<kbd>N</kbd> | **Neuen Torrent erstellen...** |
| <kbd>Ctrl</kbd>+<kbd>F</kbd> | Wechselt zum Suchfeld |
| <kbd>Ctrl</kbd>+<kbd>P</kbd> | **Einstellungen** |
| <kbd>Ctrl</kbd>+<kbd>G</kbd> | **Einrichtungsassistent** |
| <kbd>Ctrl</kbd>+<kbd>L</kbd> | **Rookparcel sperren**. Es funktioniert in jedem Rookparcel-Fenster (Einstellungen, Eigenschaften, Neuen Torrent hinzufügen und die anderen), nicht nur im Hauptfenster. *Neu in 1.2.76; vorher tat es nichts, solange ein Dialog offen war.* |
| <kbd>Ctrl</kbd>+<kbd>Q</kbd> | **Beenden**: beendet Rookparcel, auch wenn das Fenster sonst in den Infobereich geschlossen würde |
| <kbd>Ctrl</kbd>+<kbd>S</kbd> | Die ausgewählten Torrents **Starten** |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd> | Die ausgewählten Torrents **Anhalten** |
| <kbd>Ctrl</kbd>+<kbd>T</kbd> | Die ausgewählten Torrents **Stoppen** |
| <kbd>Delete</kbd> | **Entfernen** |
| <kbd>Shift</kbd>+<kbd>Delete</kbd> | Entfernen und die Daten löschen |
| <kbd>Ctrl</kbd>+<kbd>A</kbd> | Wählt alle Torrents aus; in der Registerkarte „Dateien“ die Dateien, die ihr Filter anzeigt |
| <kbd>Enter</kbd> in der Torrent-Liste | **Eigenschaften** |
| <kbd>F1</kbd> in den Einstellungen | Zeigt die Hilfe zur Einstellung mit dem Fokus |
| <kbd>Escape</kbd> | Leert das Suchfeld oder den Filter der Registerkarte „Dateien“; schließt Dialoge |

Was sich von Windows unterscheidet:

- Starten, Anhalten, Stoppen, Eigenschaften und Entfernen haben dieselben Tasten wie unter Windows.
- <kbd>Ctrl</kbd>+<kbd>F</kbd> wechselt zum Filterfeld der Registerkarte „Dateien“, wenn der Fokus in dieser Registerkarte liegt, wie unter Windows.
- Im Ordnerbaum der Registerkarte „Dateien“ öffnen und schließen <kbd>Right</kbd> und <kbd>Left</kbd> Ordner wie unter Windows.
- <kbd>Ctrl</kbd>+<kbd>Q</kbd> beendet das Programm; unter Windows gibt es kein Tastenkürzel zum Beenden.
- Die Tasten des Fensters „Neuen Torrent hinzufügen“ sind dieselben wie unter Windows.

## macOS

In der kommenden Mac-App setzt oder entfernt die <kbd>Leertaste</kbd> unter **Neuen Torrent hinzufügen** die Häkchen der ausgewählten Dateien und Ordner.

Die macOS-App verwendet <kbd>⌘</kbd> (Command), wo Windows <kbd>Ctrl</kbd> verwendet, und die eigenen Tasten des Macs, wo sie sich unterscheiden. Die Tastenkürzel stehen neben den Menüeinträgen in der Menüleiste.

| Tasten | Was sie bewirken |
|---|---|
| <kbd>⌘</kbd>+<kbd>,</kbd> | **Rookparcel > Einstellungen** |
| <kbd>⌘</kbd>+<kbd>G</kbd> | **Rookparcel > Einrichtungsassistent** |
| <kbd>⌘</kbd>+<kbd>H</kbd> | Blendet Rookparcel aus (<kbd>⌥</kbd>+<kbd>⌘</kbd>+<kbd>H</kbd> blendet die anderen Apps aus) |
| <kbd>⌘</kbd>+<kbd>Q</kbd> | **Rookparcel beenden**, auch wenn das Fenster sonst in die Menüleiste geschlossen würde |
| <kbd>⌘</kbd>+<kbd>O</kbd> | **Datei > Torrent hinzufügen...** |
| <kbd>⌘</kbd>+<kbd>U</kbd> | **Datei > Torrent von URL hinzufügen...** |
| <kbd>⌘</kbd>+<kbd>N</kbd> | **Datei > Neuen Torrent erstellen...** |
| <kbd>⌘</kbd>+<kbd>L</kbd> | **Datei > Rookparcel sperren** |
| <kbd>⌘</kbd>+<kbd>W</kbd> | **Datei > Fenster schließen**: Ist **Beim Schließen in den Infobereich** eingeschaltet, läuft Rookparcel in der Menüleiste weiter |
| <kbd>⌘</kbd>+<kbd>A</kbd> | **Bearbeiten > Alle auswählen**: alle Torrents in der Liste oder den Text in einem Feld |
| <kbd>⌘</kbd>+<kbd>F</kbd> | **Bearbeiten > Suchen...**: wechselt zum Suchfeld in der Symbolleiste; in der Registerkarte „Dateien“ zu ihrem Filterfeld |
| <kbd>⌥</kbd>+<kbd>⌘</kbd>+<kbd>T</kbd> | **Darstellung > Symbolleiste anzeigen** |
| <kbd>⌃</kbd>+<kbd>⌘</kbd>+<kbd>S</kbd> | **Darstellung > Seitenleiste einblenden** (die Kategorienliste) |
| <kbd>⌃</kbd>+<kbd>⌘</kbd>+<kbd>F</kbd> | **Darstellung > Vollbildmodus aktivieren** |
| <kbd>⌘</kbd>+<kbd>S</kbd> | **Torrent > Starten** |
| <kbd>⇧</kbd>+<kbd>⌘</kbd>+<kbd>P</kbd> | **Torrent > Anhalten** |
| <kbd>⌘</kbd>+<kbd>T</kbd> | **Torrent > Stoppen** |
| <kbd>⌘</kbd>+<kbd>⌫</kbd> oder <kbd>⌫</kbd> in der Liste | **Torrent > Entfernen** |
| <kbd>⌥</kbd>+<kbd>⌘</kbd>+<kbd>⌫</kbd> | **Torrent > Entfernen und Daten löschen**: entfernt die Torrents und löscht ihre Dateien |
| <kbd>⌘</kbd>+<kbd>I</kbd> oder <kbd>Return</kbd> in der Liste | **Torrent > Eigenschaften** |
| <kbd>⌘</kbd>+<kbd>M</kbd> | **Fenster > Im Dock ablegen** |

Was sich von Windows unterscheidet:

- Die Einstellungen öffnen Sie mit <kbd>⌘</kbd>+<kbd>,</kbd>, wie in anderen Mac-Apps, nicht mit <kbd>Ctrl</kbd>+<kbd>P</kbd>.
- Entfernen ist <kbd>⌘</kbd>+<kbd>⌫</kbd> (Delete) und Eigenschaften <kbd>⌘</kbd>+<kbd>I</kbd>.
- Das Kontextmenü der Torrent-Liste hat dieselben Einträge wie das Menü **Torrent**; auch ein Control-Klick öffnet es.
- **Bearbeiten** hat das übliche Widerrufen, Ausschneiden, Kopieren und Einsetzen für Textfelder.

*Die native macOS-App ist neu in 1.2.19.*

## Weboberfläche

In der Torrent-Liste der Weboberfläche (klicken Sie zuerst auf die Liste, damit sie die Tastatur erhält):

| Tasten | Was sie bewirken |
|---|---|
| <kbd>Up</kbd>, <kbd>Down</kbd>, <kbd>Page Up</kbd>, <kbd>Page Down</kbd>, <kbd>Home</kbd>, <kbd>End</kbd> | Verschieben die Auswahl |
| <kbd>Shift</kbd> mit diesen Tasten | Erweitert die Auswahl |
| <kbd>Ctrl</kbd> mit diesen Tasten | Verschiebt den Fokus, ohne die Auswahl zu ändern |
| <kbd>Ctrl</kbd>+<kbd>Space</kbd> | Fügt die Zeile mit dem Fokus zur Auswahl hinzu oder nimmt sie heraus |
| <kbd>Space</kbd> | Die ausgewählten Torrents **Anhalten** |
| <kbd>Delete</kbd> | **Entfernen** |
| <kbd>Shift</kbd>+<kbd>Delete</kbd> | Entfernen und die Daten löschen |
| <kbd>Ctrl</kbd>+<kbd>A</kbd> | Wählt alle Torrents aus |
| <kbd>Shift</kbd>+<kbd>F10</kbd> oder die Menütaste | Öffnet das Kontextmenü |
| <kbd>Escape</kbd> | Schließt ein offenes Menü |

An anderen Stellen der Weboberfläche:

| Tasten | Was sie bewirken |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>P</kbd> | Öffnet die **Einstellungen** (nicht, solange das Fenster „Hinzufügen“ oder „Eigenschaften“ offen ist) |
| <kbd>Escape</kbd> im Filterfeld | Leert es und wechselt zur Liste |
| <kbd>Enter</kbd> im Filterfeld | Im Fenster „Hinzufügen“: wechselt zur Liste |
| <kbd>F1</kbd> in den Einstellungen | Setzt den Fokus in die Hilfe zur Einstellung, damit Sie scrollen können. Mit F1 kehren Sie zur Einstellung zurück |
| <kbd>Ctrl</kbd>+<kbd>Enter</kbd> in den Einstellungen | **OK** |
| <kbd>Enter</kbd> im Wertfeld der Seite „Erweitert“ | Setzt den Wert |
| <kbd>Escape</kbd> in den Einstellungen | Schließt sie wie **Abbrechen** |
| <kbd>Up</kbd>, <kbd>Down</kbd>, <kbd>Home</kbd>, <kbd>End</kbd> in der Liste der Einstellungsseiten | Wechseln zwischen den Seiten |
| <kbd>Ctrl</kbd>+<kbd>Enter</kbd> in den Torrent-Eigenschaften | **OK** (<kbd>Enter</kbd> allein fügt im Tracker-Feld eine Zeile hinzu) |

In der Registerkarte „Dateien“ und in der Dateiliste des Fensters „Hinzufügen“:

| Tasten | Was sie bewirken |
|---|---|
| <kbd>Up</kbd>, <kbd>Down</kbd>, <kbd>Home</kbd>, <kbd>End</kbd> | Verschieben den Fokus (mit <kbd>Shift</kbd> erweitern sie die Auswahl) |
| <kbd>Right</kbd>, <kbd>Left</kbd> | Im Ordnerbaum: einen Ordner öffnen oder schließen; bei einer Datei oder einem geschlossenen Ordner springt <kbd>Left</kbd> zum übergeordneten Ordner, und <kbd>Right</kbd> bei einem offenen Ordner zu seinem ersten Eintrag |
| <kbd>Space</kbd> | Im Fenster „Hinzufügen“: setzt oder entfernt das Häkchen bei den ausgewählten Dateien und Ordnern |
| Buchstaben | Wählen die nächste Zeile aus, deren Name damit beginnt |
| <kbd>Ctrl</kbd>+<kbd>F</kbd> | Wechselt zum Filterfeld |
| <kbd>Ctrl</kbd>+<kbd>A</kbd> | In der Registerkarte „Dateien“: wählt die sichtbaren Dateien aus |
| <kbd>Escape</kbd> im Filterfeld | Leert es (im Fenster „Hinzufügen“ schließt es das Fenster, wenn das Feld schon leer ist) |
| <kbd>Enter</kbd> im Filterfeld | Wechselt zur Liste |

Auf einem Mac funktioniert <kbd>Command</kbd> überall dort, wo die Weboberfläche <kbd>Ctrl</kbd> nennt. Die eigenen Tastenkürzel Ihres Browsers können manche Tasten vorher belegen. Siehe [Weboberfläche](Weboberfläche).
