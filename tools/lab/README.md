# Obsidian Practice Lab

Ein separates lokales Werkzeug für Obsidian 0.30 und Java 26.4.1 (Protokoll 779). Es verwendet die normalen Netzwerkpakete und Practice-Befehle. Du brauchst keinen zweiten Account. Das Lab startet eine eigene Testinstanz und verbindet erst auf deine Anweisung virtuelle Spieler.

## Live-Übersicht

Unter **Karte** zeigen die Miniaturen die Lobby und alle zehn Arenen einschließlich Dohyo, Sakura, Reef und Eclipse. Jede Karte lässt sich vergrößern, verschieben und von oben betrachten. Die Zahl auf der Miniatur steht für parallele Matches. Über die Matchauswahl unten links lässt sich bei gleicher Karte zwischen den Instanzen wechseln. **Matches** zeigt die laufenden Partien in einem Raster. Ein Klick öffnet die 3D-Kamera der gewünschten Arena.

### Kampf aus der Nähe

**Matches** öffnen und die gewünschte Begegnung anklicken. Alternativ im Kartenmodus eine belegte Arena und dann **Kamera** wählen. Mit gedrückter Maustaste drehen, per Mausrad oder Plus und Minus zoomen, über die Prozentangabe zurücksetzen. **Alle im Bild** passt die Entfernung an den Abstand der Kämpfer an. Im selben Menü lässt sich eine einzelne Person verfolgen. **Karte** kehrt zur Übersicht zurück.

Die lokale WebGL-Ansicht rekonstruiert Positionen und Blickrichtung. Das Lab fragt bei geöffneter Kamera etwa alle 100 ms den aktuellen Zustand ab und glättet die Bewegung dazwischen. Die Figuren, Waffenbewegungen und Schadensanzeige sind vereinfachte Darstellungen. Projektile, Partikel, Skins und das komplette Flüssigkeitsverhalten des Java-Clients werden nicht simuliert. In BuildUHC stellt die Kamera bis zu 512 beobachtete Einzelblockänderungen pro Arena dar. Bei fehlendem WebGL bleibt die Karte nutzbar. Es wird kein zusätzlicher Account angemeldet.

Mit **Analyse** blendest du Hitboxen, Bewegungsvektoren und den letzten empfangenen Impuls ein. Die gestrichelte Linie zeigt den kürzesten Abstand vom Auge zur Zielbox. Die violette Linie zeigt bei bekannter Blickrichtung eine Referenz von drei Blöcken. Die Reichweite beim Schlag schätzt der virtuelle Client beim Absenden des Angriffs. Der Server kann den Treffer ablehnen.

### Aufnahme und Replay

1. **Aufnahme** drücken und die Seite sichtbar lassen. Du kannst direkt mit den Beispieldaten üben. Während der Aufnahme fragt das Lab etwa alle 100 ms Positionen, Messwerte und die jüngsten Ereignisse ab. Verdeckte Tabs pausieren die Abfrage. In der Aufzeichnung können dadurch Lücken entstehen.
2. **Beenden** drücken. Die Aufnahme endet auch bei 2.400 Bildern oder knapp 24 MiB. Der Clip liegt nur im Arbeitsspeicher des Tabs. Über **Export** als JSON sichern, bevor du die Seite neu lädst oder eine neue Aufnahme beginnst. Die Datei enthält Spielernamen und Protokollauszüge.
3. Eine laufende Testserie zuerst abschließen oder stoppen. **Replay** öffnet den Clip, **Import** lädt einen zuvor exportierten Clip. Mit dem Schieberegler springst du zu einem Bild, mit den Pfeiltasten im Bedienfeld gehst du bildweise vor oder zurück. Der Geschwindigkeitswähler reicht von 0,1× bis 2×. Auch die 3D-Kamera und **Analyse** funktionieren bei der Wiedergabe.
4. Über **Zurück zu Live** wechselst du zur aktuellen Sitzung. Während des Replays sind die Spielaktionen gesperrt. Manuell verbundene Spieler und die Testinstanz laufen weiter.

Das Replay bildet die beobachteten Zustände ab. Es enthält keine vollständige Paketaufzeichnung und führt die Partie beim Import nicht erneut aus.

### Spieler und Kartendaten

Die Köpfe sind lokal erzeugte Pixelporträts, die vom Namen abhängen. Die Offline-Testspieler besitzen keine hinterlegten Account-Skins. Bei überlappenden Figuren weist eine Linie zum jeweiligen Standort. Die Darstellung basiert auf den ursprünglichen Blocklayouts. Nachträglich gebaute Blöcke und Flüssigkeiten verändern die statischen Kartenminiaturen nicht. Die Positionsdaten stammen aus der Sicht der virtuellen Clients und deren Bewegungsvorhersage. Sichtbare Java-Gäste werden ohne geschätzte Lebenspunkte angezeigt. Die Matchkennung dient der Zuordnung innerhalb des Labs.

Wähle einen Kopf oder eine Zeile in der Spielerliste. Die Detailansicht folgt dem Spieler bei einem Kartenwechsel. Bei manuellen Spielern öffnet **Spieler steuern** nur die passenden Aktionen. Angriffe zählen gesendete Angriffsversuche. Die Angabe neben dem Herz ist der HP-Wert bis 20. Bei laufenden Matches aktualisiert sich die Ansicht rund alle 400 ms. Ab fünf Einträgen erscheinen Suche und Statusfilter.

**Beispiel mit 24 Spielern ansehen** zeigt fiktive Daten ohne API-Anfragen oder Spielaktionen. Das Beispiel lässt sich auch direkt als lokale Datei über public/index.html und den Beispiel-Link öffnen. Bei einem bereits laufenden Test geht dieser unabhängig von der Anzeige weiter.

## Einen Gegner hinzufügen

Über **Test starten** im Kopfbereich planst du eine Serie. Der Fortschritt bleibt beim Seitenwechsel sichtbar. Über **Matches → Match auswählen → 3D-Kamera** kannst du ein Duell verfolgen.

1. Im Projektordner **Start-Lab.cmd** öffnen. Dafür brauchst du Node.js 22 oder neuer und die mitgelieferte `obsidian-0.30.exe`. Der Starter öffnet das [Dashboard](http://127.0.0.1:8767) und eine leere lokale Testinstanz. Falls sich der Browser nicht öffnet, die Adresse manuell aufrufen.
2. In Minecraft Java über **Direktverbindung** mit `127.0.0.1:25566` verbinden. Der normale Server auf Port 25565 wird nicht verwendet.
3. Im Dashboard unter **Spieler → Testspieler** den Spieler **LabNova** hinzufügen, **Kämpfen** und die automatische Annahme auswählen.
4. Im Spiel `/obsidian duel LabNova classic` eingeben. Alternativ im Dashboard **Unranked beitreten** auswählen und selbst mit `/obsidian queue classic` derselben Warteschlange beitreten.
5. Mit **Aufgeben** eine laufende Partie aufgeben. **Verbindung trennen** schließt die Verbindung. Mit **Strg+C** in der Lab-Konsole den Testserver und das Dashboard beenden. Das Schließen des Browser-Tabs allein beendet die Prozesse nicht.

Der Gegner kann stehen bleiben, sich nähern oder kämpfen. Er reagiert auf Treffer und nutzt je nach Kit Heiltränke, Suppe, Äpfel, Bogen oder Perlen. Die Bewegung orientiert sich an der ebenen Kampffläche auf Höhe 65 oder am Dohyo-Ring auf Höhe 71. Der virtuelle Gegner beherrscht keine komplexe Wegfindung. Für manuelle Teamkämpfe einen Gegner als Ziel eintragen. Im automatischen 2v2 übernimmt das Werkzeug die Zielzuordnung.

Über das Dashboard kannst du Duelle und Partys verwalten, zuschauen oder einen Rückkampf anfordern. Bei aktivierter automatischer Annahme werden sowohl Duell- als auch Party-Einladungen angenommen. Im Feld für Practice-Befehle reichen zum Beispiel `vote Highlands`, `party split classic`, `party leave`, `profile` und `history`. Das Lab erlaubt nur die in rules.mjs freigegebenen Practice-Befehle.

### Kits und Warteschlange

Die 14 Kits stehen für direkte Duelle und Warteschlangen zur Verfügung. Benutze im Spiel zum Beispiel `/obsidian duel LabNova boxing`. Im Dashboard ergänzt **Weiterer Practice-Befehl** das Präfix `/obsidian` selbst.

| Eingabe im Dashboard | Wirkung |
| --- | --- |
| `queue sumo` | Unranked auf Dohyo beitreten |
| `ranked archer` | In die gewertete Archer-Warteschlange einreihen |
| `queue status` | Aktuellen Stand abfragen |
| `queue ping 100` | Ping-Grenze beim Matchmaking einstellen |
| `queue region any` | Regionseinschränkung aufheben |
| `vote Dohyo` | Kartenstimme abgeben |
| `top boxing` | Rangliste für Boxing abfragen |

**Simulierter Ping** lässt sich beim Hinzufügen, in den Verhaltenseinstellungen und für eine Testserie setzen. Wähle Aus, 10, 30, 60, 100 oder 150 ms. **Gemischt** verteilt die fünf Verzögerungen reihum. Nach der Anmeldung verzögert der virtuelle Client eingehende und ausgehende Daten jeweils um die Hälfte des Werts. Der eigene Java-Client bleibt davon unberührt. Die tatsächliche Laufzeit kann durch Serverlast und lokale Verarbeitung höher ausfallen. Paketverlust und wechselnde Netzqualität werden nicht simuliert. Der Befehl `queue ping` ändert nur den Suchfilter.

## Automatische Serien

Vor dem Start alle manuellen Testspieler trennen und selbst die Testinstanz verlassen. Bis zum Ende der Serie nicht erneut verbinden. Die Schaltfläche **Testserie starten** startet die gewählte Serie. Es gibt keinen automatischen Start beim Öffnen, Aktualisieren oder Neustarten. Zwei bis 32 virtuelle Spieler, maximal 100 Runden pro Gruppe. Bei einem Fehler endet die Serie mit einer Meldung im Protokoll. Stoppen trennt alle Spieler der Serie.

| Szenario | Geprüfter Ablauf |
| --- | --- |
| Kit-Rotation | Unranked ab dem ausgewählten Kit, anschließend zyklischer Wechsel. Für alle 14 Kits mindestens 14 Runden wählen. |
| Ranked | Getrennte Queue, Sieg und Niederlage, symmetrische Elo-Änderung und Abgleich mit dem Profil. |
| Verbindungsabbruch | Ein Gegner trennt sich nach dem Countdown. Der andere erhält den Sieg. Der getrennte Spieler meldet sich mit derselben Identität erneut an. |
| Party · 2v2 | Einladungen und Beitritt, Teams aus jeweils zwei Spielern, gemeinsame Wertung. Spielerzahl durch vier teilbar. |
| BuildUHC | Ein Spieler platziert einen Block, prüft den Verbrauch und gibt auf. Ab zwei Runden prüft das erneute Platzieren an derselben Stelle auch die Wiederverwendung des Bauplatzes. |

Die Rotation folgt dieser Reihenfolge ab dem gewählten Startkit und beginnt danach wieder vorne.

1. `classic`, `nodebuff`, `combo`, `builduhc`
2. `boxing`, `sumo`, `soup`, `gapple`
3. `bedfight`, `fireballfight`, `pearlfight`, `archer`, `bridge`, `stickfight`

Das Lab prüft die sichtbaren Gegner, die Startausrüstung stichprobenartig, die Rückkehr zur Lobby sowie Leben und Inventar. Bei Sumo und StickFight prüft es auch Karte und Starthöhe. Eine erfolgreiche Serie belegt nicht, dass jede einzelne Spielregel oder jeder natürliche Siegweg des Kits funktioniert.

Bei Rotation, Ranked und 2v2 erzwingt das Lab nach 30 Sekunden ohne Entscheidung eine Aufgabe. Für Gapple, Boxing, Soup, Bridge, BedFight und FireballFight sind es 90 Sekunden. Solche Aufgaben werden protokolliert. Siege und Niederlagen zählen die beteiligten Spieler. Die Anzeige für TPS, MSPT, Spielerzahl und unter Windows den Arbeitsspeicher der Serverinstanz aktualisiert sich etwa alle fünf Sekunden. Diese lokalen Testläufe ersetzen keine Latenztests mit echten Spielern.

### Messwerte und Fehlerberichte

Öffne **Leistung & Fehler** für die Verlaufskurven von TPS, Millisekunden pro Tick und Arbeitsspeicher. Live zeigt das Dashboard bis zu 120 Stichproben, bei der Wiedergabe bis zu 120 Bilder bis zur gewählten Position. Mehrere Stichproben können denselben Servermesswert enthalten. Bei einer kontrollierten Aufgabe oder einem Serienfehler hält das Lab bis zu zehn Berichte vor. **Bericht exportieren** speichert einen JSON-Schnappschuss mit Grund, Spielern, Messwerten und den letzten 20 Ereignissen. Sichere benötigte Berichte vor dem Beenden der Sitzung. Fehlerberichte lassen sich nicht als Replay importieren.

## Trennung und Betrieb

Jeder Start nutzt einen neuen Ordner unter `%TEMP%\obsidian-lab-…`. Dort liegen Konfiguration, Welt, SQLite und Sicherungen dieser Sitzung. Die Konsole zeigt den Pfad an. Die Sitzung bleibt nach dem Beenden zur Untersuchung erhalten. Das Lab kopiert keine Spielerprofile oder Zugangsdaten. Die beiden Listener verwenden ausschließlich IPv4-Loopback. Keine Ports weiterleiten. Bei belegten Ports bricht der Start ab. Das Tool benötigt keine npm-Pakete.

Alternativ aus dem Projektordner ohne automatisches Öffnen des Browsers starten mit `node tools/lab/main.mjs --launch`. Nur die folgenden Offline-Prüfungen arbeiten ohne Server und ohne Spielverbindungen.

```powershell
node --test tools/lab/monitor.test.mjs tools/lab/client.test.mjs tools/lab/fight.test.mjs tools/lab/rules.test.mjs
```

## Kartendaten neu erzeugen

Die gerenderten Ansichten sind enthalten. Nach Änderungen an den Layouts im Projektordner unter PowerShell 7.4+ ausführen. Dafür werden Rust und Node.js 22.2 oder neuer benötigt.

```powershell
cargo build -p obsidian-practice
rustc --edition 2024 tools/lab/export-layouts.rs --extern obsidian_practice=target/debug/libobsidian_practice.rlib -o "$env:TEMP/obsidian-atlas.exe"
& "$env:TEMP/obsidian-atlas.exe" > "$env:TEMP/obsidian-layouts.txt"
node tools/lab/render-maps.mjs "$env:TEMP/obsidian-layouts.txt"
```
