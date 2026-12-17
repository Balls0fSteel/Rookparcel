*Dies ist eine Übersetzung der englischen Seite [Transfer cap](https://github.com/Balls0fSteel/Rookparcel/wiki/Transfer-cap). Maßgeblich ist die englische Seite.*

# Übertragungslimit

Diese Seite behandelt das Übertragungslimit von Rookparcel: eine Obergrenze dafür, wie viele Daten Rookparcel in einem Zeitraum senden und empfangen darf. Ist sie erreicht, hält Rookparcel alle Übertragungen an. Das ist gedacht für Mobilfunktarife und andere Verbindungen, die nach Datenmenge abrechnen oder drosseln. Es funktioniert wie das Übertragungslimit (Transfer Cap) von µTorrent 2.2.1.

*Neu in 1.3.47 (die Seite und das Limit), 1.3.48 (Erkennung getakteter Verbindungen unter Windows, GTK und `rookparcel-nox`) und 1.3.49 (die Diagramme im Tab Geschwindigkeit). Noch in keiner veröffentlichten Version.*

## Was es tut

Sie wählen eine Menge, zum Beispiel 30 GB, und einen Zeitraum: entweder die letzten Tage oder jeden Monat ab einem Tag Ihrer Wahl (dem Abrechnungstag Ihres Tarifs). Rookparcel zählt den Datenverkehr dieses Zeitraums. Bei 90 % des Limits kann es Sie warnen. Ist das Limit erreicht, stoppt es alle Übertragungen: Die Torrents halten an, das DHT stoppt und eingehende Verbindungen werden abgelehnt. Die Übertragungen starten von selbst wieder, wenn der Zeitraum unter das Limit fällt (zum Beispiel wenn der älteste Tag herausfällt oder der neue Monat beginnt), wenn Sie das Limit erhöhen oder ausschalten oder wenn Sie **Trotzdem fortsetzen** wählen.

Das Limit ist ausgeschaltet, bis Sie es einschalten.

## Einrichten

1. Öffnen Sie **Optionen > Einstellungen > Übertragungslimit**.
2. Setzen Sie das Häkchen bei **Übertragungslimit aktivieren**.
3. Wählen Sie unter **Limittyp:**, welcher Datenverkehr zählt: **Uploads**, **Downloads** oder **Uploads + Downloads**.
4. Geben Sie die Menge unter **Bandbreitenlimit:** ein und wählen Sie daneben **MB** oder **GB**. Der Standardwert ist 30 GB.
5. Wählen Sie unter **Zeitraum:** **Die letzten Tage** (und stellen Sie **Tage:** ein) oder **Jeden Monat** (und stellen Sie **Beginnt am Tag:** ein).
6. Wählen Sie unter **Datenverkehr zählen:**, wann der Datenverkehr zählt. Lassen Sie **Immer** stehen, wenn das Limit nicht nur für getaktete Verbindungen gelten soll ([siehe unten](#bei-getakteten-verbindungen)).
7. Lassen Sie **Warnen bei 90 % des Limits** angehakt, wenn Sie vor dem Erreichen des Limits einen Hinweis möchten.
8. Klicken Sie auf **OK**.

Ist die Menge null, lehnt **OK** mit „Das Übertragungslimit muss größer als null sein." ab. Haben Sie unter **Datenverkehr zählen:** einen Adapter gewählt, der nicht mehr in der Liste steht, werden Sie aufgefordert: „Wählen Sie den Netzwerkadapter, dessen Datenverkehr zum Limit zählt."

## Die Einstellungen

| Einstellung | Was sie tut |
|---|---|
| **Übertragungslimit aktivieren** | Stoppt alle Übertragungen, sobald der Datenverkehr im Zeitraum das Limit erreicht, bis der Zeitraum darunter fällt, das Limit erhöht wird oder **Trotzdem fortsetzen** gewählt wird. Das DHT stoppt ebenfalls. |
| **Limittyp:** | Welcher Datenverkehr zum Limit zählt: **Uploads** (was Rookparcel sendet), **Downloads** (was es empfängt) oder **Uploads + Downloads**. |
| **Bandbreitenlimit:** | Das Limit, daneben **MB** oder **GB**. Das sind binäre Einheiten, wie überall in Rookparcel: 1 GB sind 1024 MB. |
| **Zeitraum:** | **Die letzten Tage**: heute und die Tage davor, sodass jeden Tag der älteste Tag herausfällt. **Jeden Monat**: ab Mitternacht an dem Tag darunter, wie die Rechnung eines Mobilfunktarifs. |
| **Tage:** | Für **Die letzten Tage**: wie viele Tage, heute eingeschlossen, das Limit umfasst (1 bis 31). |
| **Beginnt am Tag:** | Für **Jeden Monat**: der Tag des Monats, an dem der Zeitraum um Mitternacht Ortszeit neu beginnt (1 bis 31). Tag 29, 30 oder 31 bedeutet den letzten Tag eines kürzeren Monats. |
| **Datenverkehr zählen:** | Wann Datenverkehr zählt: **Immer**, **Bei getakteten Verbindungen** oder **Solange *Adapter* verbunden ist**, mit einem Eintrag für jeden Netzwerkadapter. Datenverkehr, der nicht zählt, steht trotzdem im Verlauf. |
| **Warnen bei 90 % des Limits** | Zeigt einen Hinweis, sobald der Zeitraum 90 % des Limits erreicht; erneut erst, nachdem er unter 80 % gefallen ist. |
| **Verbrauchsverlauf für den gewählten Zeitraum** | Der im aktuellen Zeitraum gezählte Datenverkehr und ein Diagramm ([siehe unten](#der-verbrauchsverlauf)), mit **Verlauf zurücksetzen** und **Trotzdem fortsetzen**. |

Die Daten der Seite beruhen auf den Tagen und der Zeitzone Ihres Computers.

## Was gezählt wird

Rookparcel zählt seinen gesamten Netzwerkverkehr einschließlich der Header: Daten zu und von Peers, das DHT, Tracker und Web-Seeds. Der Zähler Ihres Anbieters kann trotzdem etwas abweichen. RSS-Feeds, Suchen und Update-Prüfungen werden nicht gezählt.

## Die Warnung und der Stopp

- **Bei 90 %** erhalten Sie, wenn **Warnen bei 90 % des Limits** an ist, einen Hinweis: „Übertragungslimit: 90.2 % verbraucht (…)." mit Ihren eigenen Zahlen. Er kommt erst wieder, nachdem der Verbrauch unter 80 % gefallen ist.
- **Beim Limit** erhalten Sie „Übertragungslimit erreicht (…): Alle Übertragungen sind gestoppt." und die Statusleiste zeigt **Durch Übertragungslimit gestoppt**. Klicken Sie darauf, um die Seite Übertragungslimit zu öffnen (der Tooltip sagt „Klicken, um die Einstellungen des Übertragungslimits zu öffnen").
- **Wenn die Übertragungen wieder laufen**, schreibt das Protokoll „Übertragungslimit: Die Übertragungen laufen wieder."

Die Hinweise erscheinen als Benachrichtigung des Systems (unter Windows als Sprechblase im Infobereich, siehe [Infobereich, Benachrichtigungen und Autostart](Infobereich-Benachrichtigungen-und-Autostart)), wenn **Sprechblasen im Infobereich anzeigen** eingeschaltet ist, und jeder wird auch ins Protokoll geschrieben.

**Trotzdem fortsetzen** (eine Schaltfläche auf der Seite Übertragungslimit) lässt die Übertragungen über das Limit hinaus laufen, bis der Zeitraum darunter fällt oder sich die Einstellungen des Limits ändern. Es bleibt über einen Neustart hinweg bestehen. Solange es gilt, zeigt die Statusleiste **Übertragungslimit überschritten**.

**Verlauf zurücksetzen** vergisst den Datenverkehr jedes Tages, sodass der Zeitraum bei null neu beginnt. Es fragt „Den Verbrauchsverlauf des Übertragungslimits zurücksetzen? Das kann nicht rückgängig gemacht werden." und lässt sich nicht rückgängig machen.

## Bei getakteten Verbindungen

Eine getaktete Verbindung ist eine, bei der Sie nach Datenmenge zahlen oder ein begrenztes Kontingent haben, etwa ein Mobilfunktarif oder der Hotspot eines Telefons. Steht **Datenverkehr zählen:** auf **Bei getakteten Verbindungen**, zählt nur der Datenverkehr, der gesendet wird, während das System die Verbindung als getaktet meldet oder es nicht erkennen kann, und nur dann stoppt das Limit die Übertragungen.

So erkennt das System es:

| System | Gilt als getaktet |
|---|---|
| Windows | Die Kosten des Netzwerks sind fest oder variabel: **Getaktete Verbindung** in den Netzwerkeinstellungen von Windows oder eine Mobilfunkverbindung. Rookparcel fragt etwa einmal pro Minute. |
| macOS | Die Verbindung ist *teuer* (eine Mobilfunkverbindung oder der Hotspot eines Telefons) oder *eingeschränkt* (Datensparmodus auf der Schnittstelle). |
| Linux | Mit dem GTK-Fenster: die Einstellung „getaktet" von NetworkManager, über GIO. Mit `rookparcel-nox`: die Einstellung „getaktet" von NetworkManager, etwa einmal pro Minute über `busctl` gelesen, wenn `busctl` und NetworkManager vorhanden sind. |
| FreeBSD, Container, überall sonst | Unbekannt. |

Kann das System es nicht sagen, steht auf der Seite „Dieses System kann nicht erkennen, ob die Verbindung getaktet ist, daher zählt der gesamte Datenverkehr." und das Limit gilt. Ist die Verbindung nicht getaktet, steht dort „Das Limit gilt jetzt nicht: Der Datenverkehr zählt nicht dazu."

### Stattdessen einen Adapter wählen

**Solange *Adapter* verbunden ist** zählt den Datenverkehr nur, solange dieser Netzwerkadapter verbunden ist, zum Beispiel das Tethering Ihres Telefons. Das funktioniert auf jedem System.

## Der Verbrauchsverlauf

Unter **Verbrauchsverlauf für den gewählten Zeitraum** zeigt die Seite:

- wie viel verbraucht ist, etwa „1.2 GB von 30.0 GB verbraucht (4.0 %)", oder „Das Übertragungslimit ist ausgeschaltet.";
- **Hochgeladen:** und **Heruntergeladen:** für den Zeitraum, „Seit *Datum*" und bei **Jeden Monat** „Beginnt erneut am *Datum*";
- ein Diagramm mit einem Balken pro Tag. Downloads sind unter den Uploads in den Farben des Geschwindigkeitsdiagramms gezeichnet, die Tage des aktuellen Zeitraums sind schattiert, die laufende Summe ist eine Linie in der Akzentfarbe und das Limit eine Linie in der Textfarbe.

Kann die Verlaufsdatei nicht gelesen werden, steht auf der Seite „Der Verbrauchsverlauf konnte nicht gelesen werden und beginnt neu."; kann sie nicht geschrieben werden, „Der Verbrauchsverlauf kann nicht gespeichert werden."

## Statistik und der Tab Geschwindigkeit

**Hilfe > Statistik** hat zwei Gruppen für das Limit:

- **Heute**: **Hochgeladen:** und **Heruntergeladen:** seit Mitternacht Ortszeit.
- **Übertragungslimit**: **Verbraucht:** (dieselbe Zeile wie oben oder „Das Übertragungslimit ist ausgeschaltet.") und **Zeitraum seit:**.

Der Tab **Geschwindigkeit** im Detailbereich hat eine Auswahlliste für sein Diagramm (wie in µTorrent 2.2.1):

- **Uploads + Downloads**: die Geschwindigkeiten der letzten zehn Minuten, wie bisher.
- **Übertragungslimit**: der Zeitraum bisher im Vergleich zum Limit. Ist das Limit aus, sagt der Tab das.
- **Übertragungsverlauf**: jedes gezählte Byte, ein Balken pro Tag über 60 Tage, ohne Limitlinie, unabhängig davon, ob der Datenverkehr zum Limit zählte.

Die Auswahl gilt, bis Sie Rookparcel schließen. Siehe [Torrent-Details und Dateien](Torrent-Details-und-Dateien#geschwindigkeit).

## Wo der Verlauf liegt

Der Verlauf ist die Datei `usage.dat` im selben Ordner wie die Torrent-Liste (unter Windows und macOS der Ordner `state`). Sie enthält den Datenverkehr jedes Tages der letzten 400 Tage. Siehe [Wo Rookparcel seine Dateien ablegt](Wo-Rookparcel-seine-Dateien-ablegt).

Um neu anzufangen, verwenden Sie **Verlauf zurücksetzen**. Verschieben Sie den Ordner, wandert der Verlauf mit.

## Unterschiede je Plattform

- **Windows:** die Seite, der Klick auf die Statusleiste und die Sprechblasen im Infobereich sind wie oben beschrieben.
- **GTK (Linux, BSD):** dieselbe Seite und Statusleiste; die Hinweise sind Desktop-Benachrichtigungen.
- **macOS:** dieselbe Seite und Statusleiste; die Hinweise sind Benutzerbenachrichtigungen. Die Prüfung auf getaktete Verbindungen nutzt die Markierungen *teuer* und *eingeschränkt* des Systems.
- **Web-UI:** Die Einstellungen der Web-UI haben ebenfalls die Seite Übertragungslimit, mit Diagramm und Schaltflächen. Ein Hinweis erscheint als Banner, das Sie schließen können, und **Durch Übertragungslimit gestoppt** in der Statusleiste öffnet die Seite. Die Web-UI eines Desktop-Fensters oder von `rookparcel-nox` zeigt das Limit des Programms, in dem sie läuft.
- **Remote-Fenster:** Ein Fenster, das mit einem anderen Rookparcel verbunden ist ([Fernsteuerung](Fernsteuerung)), folgt dem Limit und dem Verlauf seines Servers, nicht denen Ihres eigenen Computers.
- **`rookparcel-nox`:** Ohne Fenster gibt es die Warnung und den Stopp in seiner Konsole aus. Stellen Sie das Limit in den Einstellungen der Web-UI ein; siehe [rookparcel-nox betreiben](rookparcel-nox-betreiben).

## Verwandte Seiten

- [Geschwindigkeitsbegrenzung und Zeitplan](Geschwindigkeitsbegrenzung-und-Zeitplan)
- [Warteschlange und Seeding](Warteschlange-und-Seeding)
- [Einstellungen im Überblick](Einstellungen-im-Überblick#übertragungslimit)
- [Weboberfläche](Weboberfläche)
