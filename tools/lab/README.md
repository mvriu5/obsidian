# Obsidian Practice Lab

Ein separates lokales Werkzeug für Obsidian 0.16 und Java 26.4.1 (Protokoll 779). Es verwendet die normalen Netzwerkpakete und Practice-Befehle. Server-Core und Plugins bleiben unverändert.

## Live-Übersicht

Unter **Karte** zeigen die Miniaturen die Lobby und alle sechs Arenen. Jede Karte lässt sich vergrößern, verschieben und von oben betrachten. Die Zahl auf der Miniatur steht für parallele Matches. Über die Matchauswahl unten links lässt sich bei gleicher Karte zwischen den Instanzen wechseln. **Matches** zeigt die laufenden Partien in einem Raster. Ein Klick öffnet die 3D-Kamera der gewünschten Arena.

### Kampf aus der Nähe

**Matches** öffnen und die gewünschte Begegnung anklicken. Alternativ im Kartenmodus eine belegte Arena und dann **Kamera** wählen. Mit gedrückter Maustaste drehen, per Mausrad oder Plus und Minus zoomen, über die Prozentangabe zurücksetzen. **Alle im Bild** passt die Entfernung an den Abstand der Kämpfer an. Im selben Menü lässt sich eine einzelne Person verfolgen. **Karte** kehrt zur Übersicht zurück.

Die lokale WebGL-Ansicht rekonstruiert Positionen und Blickrichtung. Das Lab fragt bei geöffneter Kamera etwa alle 100 ms den aktuellen Zustand ab und glättet die Bewegung dazwischen. Die Figuren, Waffenbewegungen und Schadensanzeige sind vereinfachte Darstellungen. Projektile, Partikel, Skins und das komplette Flüssigkeitsverhalten des Java-Clients werden nicht simuliert. In BuildUHC stellt die Kamera bis zu 512 beobachtete Einzelblockänderungen pro Arena dar. Bei fehlendem WebGL bleibt die Karte nutzbar. Es wird kein zusätzlicher Account angemeldet.

### Spieler und Kartendaten

Die Köpfe sind lokal erzeugte Pixelporträts, die vom Namen abhängen. Die Offline-Testspieler besitzen keine hinterlegten Account-Skins. Bei überlappenden Figuren weist eine Linie zum jeweiligen Standort. Die Darstellung basiert auf den ursprünglichen Blocklayouts. Nachträglich gebaute Blöcke und Flüssigkeiten verändern die statischen Kartenminiaturen nicht. Die Positionsdaten stammen aus der Sicht der virtuellen Clients und deren Bewegungsvorhersage. Sichtbare Java-Gäste werden ohne geschätzte Lebenspunkte angezeigt. Die Matchkennung dient der Zuordnung innerhalb des Labs.

Wähle einen Kopf oder eine Zeile in der Spielerliste. Die Detailansicht folgt dem Spieler bei einem Kartenwechsel. Bei manuellen Spielern öffnet **Spieler steuern** nur die passenden Aktionen. Angriffe zählen gesendete Angriffsversuche. Die Angabe neben dem Herz ist der HP-Wert bis 20. Bei laufenden Matches aktualisiert sich die Ansicht rund alle 400 ms. Ab fünf Einträgen erscheinen Suche und Statusfilter.

**Beispiel mit 24 Spielern ansehen** zeigt fiktive Daten ohne API-Anfragen oder Spielaktionen. Das Beispiel lässt sich auch direkt als lokale Datei über public/index.html und den Beispiel-Link öffnen. Bei einem bereits laufenden Test geht dieser unabhängig von der Anzeige weiter.

## Einen Gegner hinzufügen

1. Im Projektordner **Start-Lab.cmd** öffnen. Dafür brauchst du Node.js 22 oder neuer und die mitgelieferte `obsidian-0.16.exe`. Der Starter öffnet das [Dashboard](http://127.0.0.1:8765) und eine leere lokale Testinstanz. Falls sich der Browser nicht öffnet, die Adresse manuell aufrufen.
2. In Minecraft Java über **Direktverbindung** mit `127.0.0.1:25566` verbinden. Der normale Server auf Port 25565 wird nicht verwendet.
3. Im Dashboard **LabNova** hinzufügen, **Kämpfen** und die automatische Annahme auswählen.
4. Im Spiel `/obsidian duel LabNova classic` eingeben. Alternativ im Dashboard **Unranked** auswählen und selbst mit `/obsidian queue classic` derselben Warteschlange beitreten.
5. Mit **Verlassen / Aufgeben** eine laufende Partie aufgeben. **Trennen** schließt die Verbindung. Mit **Strg+C** in der Lab-Konsole den Testserver und das Dashboard beenden. Das Schließen des Browser-Tabs allein beendet die Prozesse nicht.

Der Gegner kann stehen bleiben, sich nähern oder kämpfen. Er reagiert auf Treffer und nutzt je nach Kit Heiltränke, Geschwindigkeit, Äpfel und Perlen. Die Bewegung setzt die ebenen Practice-Arenen auf Höhe 65 voraus. Sie ist kein vollständiger Minecraft-Client und beherrscht keine komplexe Wegfindung. Für manuelle Teamkämpfe einen Gegner als Ziel eintragen. Im automatischen 2v2 übernimmt das Werkzeug die Zielzuordnung.

Über das Dashboard kannst du Duelle und Partys verwalten, zuschauen oder einen Rückkampf anfordern. Bei aktivierter automatischer Annahme werden sowohl Duell- als auch Party-Einladungen angenommen. Im Feld für Practice-Befehle reichen zum Beispiel `vote Highlands`, `party split classic`, `party leave`, `profile` und `history`. Das Lab erlaubt nur die in rules.mjs freigegebenen Practice-Befehle.

## Automatische Serien

Vor dem Start alle manuellen Testspieler trennen und selbst die Testinstanz verlassen. Bis zum Ende der Serie nicht erneut verbinden. Die Schaltfläche **Testserie starten** startet die gewählte Serie. Es gibt keinen automatischen Start beim Öffnen, Aktualisieren oder Neustarten. Zwei bis 32 virtuelle Spieler, maximal 100 Runden pro Gruppe. Bei einem Fehler endet die Serie mit einer Meldung im Protokoll. Stoppen trennt alle Spieler der Serie.

| Szenario | Geprüfter Ablauf |
| --- | --- |
| Kit-Rotation | Unranked ab dem ausgewählten Kit, anschließend zyklischer Wechsel. Für alle vier Kits mindestens vier Runden wählen. |
| Ranked | Getrennte Queue, Sieg und Niederlage, symmetrische Elo-Änderung und Abgleich mit dem Profil. |
| Verbindungsabbruch | Ein Gegner trennt sich nach dem Countdown. Der andere erhält den Sieg. Der getrennte Spieler meldet sich mit derselben Identität erneut an. |
| Party · 2v2 | Einladungen und Beitritt, Teams aus jeweils zwei Spielern, gemeinsame Wertung. Spielerzahl durch vier teilbar. |
| BuildUHC | Ein Spieler platziert einen Block, prüft den Verbrauch und gibt auf. Ab zwei Runden prüft das erneute Platzieren an derselben Stelle auch die Wiederverwendung des Bauplatzes. |

Das Lab kontrolliert die sichtbaren Gegner, das Kit, die Rückkehr zur Lobby sowie Leben und Inventar. Bei Rotation, Ranked und 2v2 erzwingt es nach 30 Sekunden ohne Entscheidung eine Aufgabe, damit die Serie weiterläuft. Solche Aufgaben werden protokolliert. Siege und Niederlagen zählen die beteiligten Spieler. Die Anzeige für TPS, MSPT, Spielerzahl und unter Windows den Arbeitsspeicher der Serverinstanz aktualisiert sich etwa alle fünf Sekunden. Diese lokalen Testläufe ersetzen keine Latenztests mit echten Spielern.

## Trennung und Betrieb

Jeder Start nutzt einen neuen Ordner unter `%TEMP%\obsidian-lab-…`. Dort liegen Konfiguration, Welt, SQLite und Sicherungen dieser Sitzung. Die Konsole zeigt den Pfad an. Die Sitzung bleibt nach dem Beenden zur Untersuchung erhalten. Das Lab kopiert keine Spielerprofile oder Zugangsdaten. Die beiden Listener verwenden ausschließlich IPv4-Loopback. Keine Ports weiterleiten. Bei belegten Ports bricht der Start ab. Das Tool benötigt keine npm-Pakete.

Alternativ aus dem Projektordner ohne automatisches Öffnen des Browsers starten mit `node tools/lab/main.mjs --launch`. Nur die folgenden Offline-Prüfungen arbeiten ohne Server und ohne Spielverbindungen.

```powershell
node --test tools/lab/monitor.test.mjs tools/lab/client.test.mjs tools/lab/fight.test.mjs tools/lab/rules.test.mjs
```

## Kartendaten neu erzeugen

Die gerenderten Ansichten sind enthalten. Nach Änderungen an den Layouts im Projektordner unter PowerShell 7.4+ ausführen. Dafür werden Rust und Node.js 22.2 oder neuer benötigt.

```powershell
rustc --edition 2024 tools/lab/export-layouts.rs -o "$env:TEMP/obsidian-atlas.exe"
& "$env:TEMP/obsidian-atlas.exe" > "$env:TEMP/obsidian-layouts.txt"
node tools/lab/render-maps.mjs "$env:TEMP/obsidian-layouts.txt"
```
